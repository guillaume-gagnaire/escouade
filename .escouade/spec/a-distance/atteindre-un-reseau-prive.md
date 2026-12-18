---
title: "Atteindre un réseau privé"
subject: "a-distance"
sources: ["docs/PRIVATE-NETWORK.md (ESC-551, l'étude RP-0 ; § 4.2 le protocole, § 4.3 la porte, § 4.4 les refus, § 4.5 l'appairage, § 4.6 la distribution, § 4.7 la mise à jour, § 4.8 la coupure, § 4.9 la fiche, § 5 les choix R1 à R12, § 6 les tickets RP-1 à RP-9)","Réponse de l'utilisateur du 2026-11-21 (la demande a-22 de la boîte « À toi », ESC-587) : « A · Les recommandations : V0 guidée, V2 construite »","Réponse de l'utilisateur du 2026-11-27 (ESC-600, par l'overseer) : « Les deux » (5 essais par source sans finir le code, 20 par minute sur toute l'entrée), et dire la durée et la taille du code et ce qu'elles bornent","docs/REMOTE.md : « Le mode serveur », MS-1 (ESC-514, l'appairage), MS-3 (ESC-515), « Ce qui change de machine, MS-4 » (ESC-538), « Le téléphone », « Les agents sur le serveur, en auto-hébergé »","docs/SERVER-UX.md","docs/TEAM-SERVER.md § 13","docs/security/audit-2026-11/rapport.md, § 6.1 et SEC-02","src-tauri/src/fence.rs","crates/escouade-model/src/model.rs (proxy_env, network_env)","crates/escouade-plugins/src/procs.rs (variables refusées aux plugins)","crates/escouade-gate (la porte, RP-1 : lib.rs, http.rs, socks.rs, outside.rs, env.rs, via.rs, journal.rs, lists.rs ; tests/gate.rs, le faux connecteur)","crates/escouade-gate/src/entry (l'entrée, RP-4 : mod.rs, bounds.rs, registry.rs, store.rs ; tests/entry.rs, le faux connecteur de la crate du protocole)","src-tauri/src/privatenet.rs et privatenet_tests.rs (le cœur et la porte, RP-1)","src-tauri/src/privateentry.rs et privateentry_tests.rs (le cœur et l'entrée, RP-4)","src-tauri/src/server/mod.rs (--gate, ESCOUADE_SERVER_GATE, via ; --connector-listen, connector pair, connectors)","crates/escouade-model/src/git.rs (set_net_env, les git du cœur)","crates/escouade-connector-proto (ESC-598, RP-2 : le transport, Noise IK, les trames, les versions, les bornes ; ses vecteurs dans tests/vectors.rs ; src/pairing.rs, l'appairage, ESC-599)","fuzz/fuzz_targets/connector-frames.rs, fuzz/fuzz_targets/connector-handshake.rs (ESC-598)","Demande de l'utilisateur du 2026-11-20 (ESC-551) : des agents sur un serveur Escouade qui joignent un git et des services derrière le VPN d'une entreprise","crates/escouade-connector (ESC-599, RP-3 : config.rs, ceiling.rs, guard.rs, run.rs, commands.rs, keys.rs, journal.rs, main.rs ; tests/checks.rs, service.rs, pair_and_run.rs, check_and_crate.rs)","crates/escouade-connector (ESC-602, RP-6 : update.rs, fetch.rs, service.rs ; tests/update.rs), deploy/connector (install.sh, escouade-connector.service, Dockerfile, docker-compose.yml, kubernetes.yml), scripts/connector-package.sh, connector-release.sh, connector-install-test.sh, connector-install-container.sh, connector-image-test.sh, connector-service-test.ps1, connector-deploy.test.ts ; .github/workflows/release.yml (job connector) et ci.yml (job connector) ; ce que MS-3 (ESC-515) a fait pour escouade-server (deploy/install.sh, server-install-test.sh, escouade-server update)","docs/PRIVATE-NETWORK.md (ESC-551, l'étude RP-0 ; § 4.2 le protocole, § 4.3 la porte, § 4.4 les refus, § 4.5 l'appairage, § 4.7 la mise à jour, § 4.8 la coupure, § 4.9 la fiche, § 5 les choix R1 à R12, § 6 les tickets RP-1 à RP-9)","src-tauri/src/privatelist.rs et privatelist_tests.rs (la liste d'un projet, sa proposition et la boîte, RP-5)","src-tauri/src/projectfile.rs (private_network.hosts, network_fingerprint, RP-5)","src-tauri/src/inboxviews.rs (la vue d'un connecteur coupé, RP-5)","src/components/settings/NetworkPage.svelte, ProjectNetworkPage.svelte, src/lib/private-network.ts (l'interface, RP-5)","tests/e2e/private-network.spec.ts (RP-5)","docs/PRIVATE-NETWORK.md (ESC-551, l'étude RP-0 ; § 4.2 le protocole, § 4.3 la porte et les noms en boucle locale, § 4.4 les refus, § 4.5 l'appairage, § 4.8 la coupure, § 4.9 la fiche, § 4.10 Java, § 5 les choix R1 à R12, § 6 les tickets RP-1 à RP-9)","crates/escouade-gate/src/loopback.rs et tests/loopback.rs (les noms en boucle locale, RP-7)","src-tauri/src/privatenet.rs et privatenet_tests.rs (le cœur et la porte, RP-1 ; set_loopback et extra_hosts_yaml, RP-7)","src-tauri/src/server/mod.rs (--gate, ESCOUADE_SERVER_GATE, via ; --connector-listen, connector pair, connectors ; --gate-loopback, ESCOUADE_SERVER_GATE_LOOPBACK, gate-hosts)","deploy/docker-compose.yml, deploy/coolify/docker-compose.yml et scripts/server-deploy.test.ts (sysctls, extra_hosts, RP-7)","tests/private-network (RP-8, ESC-605 : network.mjs le faux réseau, sshd.mjs, probe.mjs, e2e.mjs), tests/e2e/private-network-cases.spec.ts, crates/escouade-connector/examples/e2e-connector.rs, le job server-linux de .github/workflows/ci.yml"]
tickets: ["ESC-950","ESC-871","ESC-551","ESC-587","ESC-597","ESC-598","ESC-599","ESC-600","ESC-601","ESC-602","ESC-603","ESC-604","ESC-605","ESC-654"]
decisions: ["reseau-prive-r1-le-serveur-dans-l-entrep","reseau-prive-r2-le-connecteur-parle-par","reseau-prive-r3-une-entree-des-connecteu","reseau-prive-r4-un-plafond-au-connecteur","reseau-prive-r5-la-liste-d-un-projet-est","reseau-prive-r6-l-agent-emprunte-la-port",336,337,338,345,363,359,385,384,382,394,422]
compared: null
---

> **Décidé ; la porte (RP-1), le protocole (RP-2), le connecteur (RP-3), l'entrée des connecteurs (RP-4), l'interface (RP-5), la distribution du connecteur (RP-6) et les noms en boucle locale (RP-7) construits, le reste à venir.** L'utilisateur a choisi le 2026-11-21 (ESC-587) les recommandations de l'étude RP-0 (`docs/PRIVATE-NETWORK.md`, ESC-551) : « V0 guidée, V2 construite ». Les choix R1 à R12 ci-dessous sont donc ceux de l'étude ; R1 à R6 ont chacun une décision proposée. La construction passe par les tickets RP-1 à RP-9 (ESC-597 à ESC-605), qui mettent cette page à jour à mesure : **RP-1 (ESC-597) a construit la porte** (*La porte, construite*, plus bas). **RP-2 (ESC-598) a construit le protocole** (la crate `escouade-connector-proto`, voir *Le protocole* plus bas). **RP-3 (ESC-599) a construit le programme `escouade-connector`** (*Le connecteur, construit*, plus bas). **RP-4 (ESC-600) a construit l'entrée des connecteurs** (*L'entrée des connecteurs, construite*, plus bas) : l'appairage, l'état de chaque connecteur, les commandes servies à l'espace, la stratégie `servers.privateNetwork` ; la porte passe par ses canaux. **RP-5 (ESC-601) a construit l'interface** (*L'interface, construite*, plus bas) : Réglages de l'espace et du projet › Réseau privé, la liste proposée par le `.escouade.yml`, la boîte « À toi ». **RP-6 (ESC-602) a construit la distribution du connecteur** (*La distribution et la mise à jour du connecteur, construites*, plus bas) : les fichiers signés de la release, l'image, le service systemd et le service Windows, `update` et la mise à jour automatique. **RP-7 (ESC-603) a construit les noms en boucle locale de l'image** (*Les noms en boucle locale, construits*, plus bas), pour Java et ce qui ignore les proxys. **RP-8 (ESC-605) a essayé les trois cas de bout en bout** contre un faux réseau privé local (*Les trois cas, essayés de bout en bout*, plus bas), et y a trouvé un défaut de la porte, corrigé : le `fetch` de Node n'envoyait pas le jeton.

## Ce que c'est

Des agents qui tournent sur un serveur Escouade (voir *Le mode serveur*) joignent des services qui ne sont visibles que dans le réseau d'une entreprise, derrière son VPN : un git en SSH (`gitlab.acme.internal:22`), un registre de paquets en HTTPS (`nexus.acme.internal:443`), une API appelée par leurs tests (`api-recette.acme.internal:8443`). Ils ne joignent que les hôtes d'une liste, et l'entreprise tient cette liste.

## Les voies (R1)

- **V0, le serveur dans le réseau de l'entreprise** : guidée, rien à construire. `escouade-server` sur une machine de l'entreprise joint ce que son réseau permet ; le client l'ajoute par son adresse https, à travers le VPN de l'utilisateur. Le guide le dit, avec le proxy de sortie de l'entreprise et son certificat racine réglés dans l'espace du serveur. La meilleure quand l'entreprise l'accepte.
- **V2, `escouade-connector`** : **construite**, pour un serveur hors de l'entreprise. Un programme que l'entreprise fait tourner chez elle ouvre une connexion **sortante** vers le serveur et ne laisse passer que les connexions des agents vers sa liste. Aucun port entrant chez l'entreprise.
- **V1, le serveur client du VPN** : non construite ; le guide donne une recette par un SOCKS en espace utilisateur, derrière la porte.
- **V3, le poste en relais** : non construite (elle perd le H24 et contourne la règle du VPN).

## Les choix décidés

- **R1, les voies** : V0 guidée, V2 construite, V1 en recette du guide, V3 non construite (décision proposée `reseau-prive-r1-le-serveur-dans-l-entrep`).
- **R2, le protocole** : une WebSocket sur TLS, sortante, avec à l'intérieur une poignée de main Noise IK dont les deux clés sont épinglées à l'appairage, puis des flux « ouvre `hôte:port` » à contrôle de débit ; une crate `escouade-connector-proto` partagée ; le serveur accepte la version du connecteur et les deux mineures d'avant (`reseau-prive-r2-le-connecteur-parle-par` ; sa forme exacte : `reseau-prive-rp-2-la-forme-du-protocole`).
- **R3, l'entrée du serveur** : un port à part (`--connector-listen`, `ESCOUADE_SERVER_CONNECTOR_LISTEN`), éteint par défaut, qui ne parle que le protocole des connecteurs, jamais l'API distante ; la stratégie `servers.privateNetwork` à `false` l'empêche (`reseau-prive-r3-une-entree-des-connecteu` ; sa forme construite : `reseau-prive-rp-4-l-entree-des-connecteu`).
- **R4, où se tient la liste** : un **plafond** au connecteur, écrit par l'entreprise, que le serveur ne peut pas élargir, et une **liste par projet** au serveur, dans ce plafond, vide par défaut (`reseau-prive-r4-un-plafond-au-connecteur`).
- **R5, qui change la liste d'un projet** : l'utilisateur, dans Réglages du projet › Réseau privé ; le `.escouade.yml` du dépôt la propose, accordée par son empreinte ; une stratégie ou le `.escouade.yml` d'équipe peuvent la fixer ; jamais un agent, aucun outil MCP (`reseau-prive-r5-la-liste-d-un-projet-est`).
- **R6, comment l'agent l'emprunte** : la porte devient le seul proxy des agents (`HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY`), et `ssh` passe par `ProxyCommand="escouade-server via %h %p"` ; ensuite, dans l'image seulement, des noms en boucle locale pour ce qui ignore les proxys (`reseau-prive-r6-l-agent-emprunte-la-port` ; leur forme construite : `reseau-prive-rp-7-les-noms-en-boucle-loc`).
- **R7, le DNS** : résolu par le connecteur, des noms seulement ; l'adresse résolue vérifiée puis jointe telle quelle.
- **R8, le journal** : aux deux bouts, en JSON, chaque connexion permise ou refusée, jamais le contenu ; au serveur, les 1 000 dernières dans Réglages de l'espace › Réseau privé › Journal.
- **R9, les systèmes du connecteur** : Linux (x64, arm64), Windows (x64) et une image ; macOS se construit, sans service ni signature d'Apple (construits par RP-6 : `reseau-prive-rp-6-la-distribution-le-ser`).
- **R10, la mise à jour du connecteur** : manuelle par défaut, automatique sur demande, signée (construite par RP-6 : `reseau-prive-rp-6-la-distribution-le-ser`).
- **R11, la sortie du serveur vers Internet** : hors de ce chantier, dite dans la fiche et dans l'interface.
- **R12, plusieurs connecteurs** : un serveur, plusieurs connecteurs, un par réseau, chacun son plafond ; la redondance plus tard.

## La porte, construite (RP-1, ESC-597)

Dans `escouade-server`, la crate `escouade-gate` (la porte) et le module `privatenet` du cœur (ce que le cœur en fait). La porte demande ses connecteurs à l'entrée réelle (RP-4, *L'entrée des connecteurs, construite*) par le trait `Connectors` : leur état, leur plafond, l'ouverture d'un flux.

### Quand elle tourne

- **Éteinte par défaut**, allumée par `escouade-server --gate` ou `ESCOUADE_SERVER_GATE=1` (aussi `true`, `on`, `yes`), par `--connector-listen` avec l'entrée des connecteurs (RP-4), ou par `--gate-loopback` avec les noms en boucle locale (RP-7), avant le premier agent. Jamais sur le poste de bureau, dont les process gardent le proxy réglé comme avant (décision proposée `reseau-prive-rp-1-la-porte-s-allume-par`). La stratégie `servers.privateNetwork` à `false` l'empêche au démarrage.
- **Un port de 127.0.0.1**, choisi par le système, qui parle HTTP et SOCKS5, reconnus à leur premier octet. Une connexion d'ailleurs que la boucle locale est fermée ; 1 024 connexions à la fois au plus.

### Les jetons

- **Un jeton par agent**, dans l'adresse du proxy (`http://<jeton>:escouade@127.0.0.1:P`, `socks5h://<jeton>:escouade@127.0.0.1:P`) : 32 octets du générateur du système, en hexadécimal, qui disent l'agent et son projet. La porte n'en garde que l'empreinte (SHA-256), en mémoire ; le jeton n'est écrit ni dans un fichier ni au journal. Il revient tel quel aux redémarrages du process de l'agent, et ne vaut plus rien quand l'agent est supprimé ; un serveur redémarré en donne de nouveaux.
- **Les terminaux, les lancements (et les étapes de préparation et de nettoyage des worktrees) et les `git` du cœur** d'un projet ont chacun un jeton du projet (`terminal`, `launch`, `git` au journal à la place de l'agent).
- Reçu en HTTP par `Proxy-Authorization: Basic` (le jeton comme nom d'utilisateur, ce que les clients font d'une adresse `http://<jeton>:escouade@…` ; le mot de passe `escouade` ne dit rien et n'est jamais lu : il est là parce que le `fetch` de Node, par le proxy de l'environnement (`NODE_USE_ENV_PROXY`), n'envoie `Proxy-Authorization` que si l'adresse a un mot de passe, et un jeton seul lui valait un `407` ; trouvé par RP-8), en SOCKS5 par le nom d'utilisateur de la RFC 1929. Sans jeton, ou un jeton que la porte n'a pas donné : refusé (`407`, avec `Proxy-Authenticate` ; en SOCKS5, aucune méthode acceptée ou l'identification refusée).

### Les routes

Pour chaque connexion (`CONNECT hôte:port`, une requête en HTTP clair sous sa forme absolue, un `CONNECT` SOCKS5), l'hôte mis en forme (minuscules, sans point final, nom international en `xn--`) :

1. **Dans la liste du projet** : vers le connecteur de cet hôte (R12). Son canal coupé : refusé aussitôt ; hors de son plafond connu : refusé aussitôt ; sinon le connecteur ouvre le flux, ou dit son refus. Un connecteur qui n'est pas (plus) appairé : refusé, dit.
2. **Un nom d'un réseau privé hors de la liste** : refusé. Un nom est d'un réseau privé quand un plafond de connecteur ou la liste d'un projet le nomment, **sur n'importe quel port** : il n'est jamais résolu par le serveur ni envoyé dehors (décision proposée `reseau-prive-rp-1-les-routes-de-la-porte`).
3. **Le reste** (API des modèles, npm public, GitHub) : **directement**, ou **par le proxy réglé dans l'espace** (Réglages › Avancé › Réseau), qui passe derrière la porte, avec son mot de passe et ses exclusions (`NO_PROXY`, qui sortent directement). Un proxy réglé que la porte ne sait pas parler (`https://`, `socks5://`) : rien ne sort que ses exclusions, plutôt que de le contourner (comme « Ne jamais sortir sans le proxy »).

- **En SOCKS5, par nom** (`socks5h`) : une adresse que l'agent a résolue lui-même est prise pour une adresse, jamais pour un nom d'un réseau privé ; elle suit la route d'une adresse (un connecteur refuse une adresse littérale que son plafond n'écrit pas).
- **Une requête en HTTP clair** (`GET http://hôte/chemin`, ce que `HTTP_PROXY` fait d'une adresse `http://`) part sous sa forme d'origine vers l'hôte (sa forme absolue vers le proxy de l'espace, avec son autorisation), sans les en-têtes du proxy ni le jeton, avec `Connection: close` : une requête par connexion.

### Les refus

- **En HTTP** : `403` pour ce que la porte ou un connecteur refuse, `407` pour un jeton absent ou inconnu, `502` pour un hôte injoignable (« … est injoignable : … », « le proxy de l'espace refuse … ») ; la phrase est le corps de la réponse (en UTF-8) et sa raison, en ASCII. Les phrases, dans la langue du serveur : « gitlab.acme.internal:22 n'est pas dans la liste du projet Démo », « … n'est pas permis par le connecteur d'Acme » (avec la raison du connecteur entre parenthèses quand c'est lui qui refuse), « le réseau privé d'Acme est injoignable depuis 14:32 » (la date devant l'heure quand ce n'est pas le jour même), « la porte d'Escouade ne connaît pas ce jeton… ».
- **En SOCKS5** : « connexion non permise » (`0x02`) pour un refus, « hôte injoignable » (`0x04`) pour un échec.
- **Pour `ssh`** : `escouade-server via` écrit la phrase sur sa sortie d'erreur, qu'affiche `ssh`.
- **Un connecteur coupé** : les flux ouverts par lui sont fermés aussitôt, sans reprise (un `git fetch`, un `npm install` se relancent), et tout nouveau flux vers son réseau est refusé sans attendre.

### Le journal

Chaque connexion, permise ou refusée : l'heure, l'hôte, le port, HTTP, SOCKS ou la boucle locale (`loopback`, RP-7), la route (connecteur et lequel, direct, proxy de l'espace, refusé), la raison d'un refus, les octets dans chaque sens, la durée, l'agent et le projet ; **jamais le contenu ni un jeton**. Les 1 000 dernières sont gardées en mémoire et servies à l'espace (`private_network_journal`, RP-4) ; chacune est aussi une ligne du journal du serveur.

### Les variables

- **Les agents** (leur process, leur vue dans le terminal), **les terminaux**, **les lancements** et **les étapes des worktrees** d'un projet reçoivent la porte **à la place** du proxy réglé : `HTTPS_PROXY`, `HTTP_PROXY` et leurs minuscules vers `http://<jeton>:escouade@127.0.0.1:P`, `ALL_PROXY` et `all_proxy` vers `socks5h://<jeton>:escouade@127.0.0.1:P`, `NO_PROXY=127.0.0.1,localhost` (les serveurs de test des agents ne passent pas par elle). Les terminaux et les lancements la reçoivent que « le proxy aussi pour les terminaux » soit coché ou non : elle est la seule route vers le réseau privé (décision proposée `reseau-prive-rp-1-les-variables-et-ssh-t`). Le fichier d'autorités et `NODE_TLS_REJECT_UNAUTHORIZED` restent comme avant.
- **`GIT_SSH_COMMAND`** = la commande ssh de l'utilisateur (le `core.sshCommand` du dépôt, sinon le `GIT_SSH_COMMAND` du serveur, sinon `ssh`) suivie de `-o ProxyCommand="<escouade-server> via %h %p"` (le chemin du programme qui tourne). Posé par le cœur seul : un plugin ne peut pas le poser (`escouade-plugins::procs`).
- **`core.sshCommand`** : au démarrage d'un agent, le dépôt de son worktree reçoit la même commande dans sa configuration (celle du dépôt, partagée par ses worktrees), la commande de l'utilisateur gardée dedans ; déjà passée par la porte, rien n'est écrit. Un `git` lancé sans les variables de l'agent passe ainsi par `escouade-server via`, qui sort directement sans porte dans son environnement.
- **Les `git` du cœur** qui joignent un dépôt distant (`fetch`, fetch de fond, `pull`, `push`) dans un projet reçoivent les mêmes variables, avec le jeton `git` de leur projet ; une variable que le cœur leur donnait déjà (le ssh de Windows d'un fetch de fond) reste.
- **Un process partagé de harness** (plusieurs agents sur un même process) en a désormais un par agent, chacun ses variables.
- **Ce qui ne passe pas par la porte** : les connexions d'Escouade lui-même (le cœur, les programmes des plugins), comme avant.

### `escouade-server via <hôte> <port>`

Le `ProxyCommand` de `ssh` : il ouvre `hôte:port` comme son environnement le dit (par un `CONNECT` à la porte de son `HTTPS_PROXY`, avec le jeton, ses `NO_PROXY` en direct), passe les octets entre la connexion et son entrée et sa sortie standard, et sort à la fin de la connexion. Sans proxy dans son environnement, il se connecte directement. Il ne lit rien d'autre et n'écrit rien au journal du serveur.

### La liste par projet

- Dans `private-network.json`, au dossier des données du serveur : `{"projects": {"<id du projet>": {"hosts": [{"host": "gitlab.acme.internal", "port": 22, "connector": "<id du connecteur>"}]}}}`. Absent, ou un projet sans liste : il n'atteint rien d'un réseau privé. Un hôte illisible est laissé de côté, dit au journal ; un fichier illisible vaut une liste vide.
- Relu deux secondes au plus après un changement. L'API distante l'écrit (`private_network_set_project`, RP-4) : chaque hôte mis en forme, d'un connecteur appairé, dans son plafond connu ; l'interface (Réglages du projet › Réseau privé) est celle de RP-5. **Aucun outil MCP ne le lit ni ne l'écrit** (R5).

## L'entrée des connecteurs, construite (RP-4, ESC-600)

Dans `escouade-server` : le module `entry` de la crate `escouade-gate` (l'entrée, ses bornes, le registre des connecteurs) et le module `privateentry` du cœur (ce qu'il en garde, la stratégie, les commandes). Sa forme est la décision proposée `reseau-prive-rp-4-l-entree-des-connecteu`. Les essais passent par un faux connecteur fait de la crate du protocole, sur 127.0.0.1.

### Quand elle tourne

- **Éteinte par défaut.** `escouade-server --connector-listen <adresse:port>` (`ESCOUADE_SERVER_CONNECTOR_LISTEN`), par exemple `0.0.0.0:8443`, l'ouvre, et la porte avec elle (sans `--gate`). Une adresse et un port, toujours nommés : un port seul est refusé.
- **Elle ne parle que le protocole des connecteurs** : `/connector` (un canal) et `/connector/pair` (l'appairage), en WebSocket. Tout autre chemin répond 404 ; une requête qui n'est pas une WebSocket, un message texte, une poignée de main de l'API distante sont fermés sans réponse. L'API distante reste sur 127.0.0.1, sur son port à elle.
- **Le TLS** : un certificat à elle (`--connector-cert FICHIER` et `--connector-key FICHIER`, en PEM, ensemble ; `ESCOUADE_SERVER_CONNECTOR_CERT`, `ESCOUADE_SERVER_CONNECTOR_KEY`), ou aucun, derrière le proxy TLS d'un domaine (Traefik de Coolify, Caddy), ce que le journal dit. Noise ne dépend pas du certificat.
- **Son adresse**, que l'appairage donne au connecteur : `--connector-url wss://…/connector` (`ESCOUADE_SERVER_CONNECTOR_URL`), sinon faite de l'adresse d'écoute (le nom de la machine pour `0.0.0.0`), dite « devinée » au journal. Le serveur qui tourne l'écrit dans `connectors.json`, pour `connector pair` lancé à côté.
- `--trust-proxy` vaut aussi pour elle : la source d'une connexion d'un proxy déclaré est la dernière adresse de son `X-Forwarded-For`.
- 64 connexions au plus dont la poignée de main est en cours, 8 d'une même source (une adresse, ou un réseau IPv6 de /64 ; un proxy déclaré n'a que la borne de toutes) ; 10 s pour le TLS et la WebSocket, 30 s pour un appairage. **Au-delà, la plus ancienne est fermée pour la nouvelle**, jamais la nouvelle refusée, et une source ne ferme que les siennes : des connexions qui ne disent rien ne ferment plus l'entrée à un connecteur appairé (SR8G-03).

### L'appairage

- `escouade-server connector pair <nom>` (ou « Ajouter un connecteur » dans l'espace, RP-5, par l'API distante) : un code de **8 lettres** d'un alphabet de 32 (sans 0, O, 1 ni I : **40 bits**), montré `ABCD-EFGH`, **valable 10 minutes, une fois**, avec l'adresse de l'entrée et la commande à lancer chez l'entreprise (`escouade-connector pair <adresse> <code>`). Tapé en minuscules ou sans tiret, c'est le même code.
- Plusieurs codes peuvent attendre, un par nom ; un nouveau code pour un nom remplace celui d'avant. Un nom déjà appairé est refusé (« retire-le d'abord »). Un nom : 1 à 64 caractères, sans caractère de contrôle.
- **L'échange** (le module `pairing` de la crate du protocole, accordé avec RP-3) : `Noise_XXpsk0_25519_ChaChaPoly_BLAKE2s` sur `/connector/pair`, la clé prépartagée tirée du code (BLAKE2s) : le code ne passe jamais, même sous une inspection TLS. Le connecteur donne sa clé et sa version ; le serveur épingle la clé et répond la sienne. Une version refusée l'est avant, sans consommer le code. Ensuite, un canal n'est accepté que par ces deux clés.
- **Un code faux, expiré ou déjà utilisé** est fermé sans un mot, comme une clé inconnue, et **n'annule jamais le code qui attend** (comme pour un appareil, ESC-654).
- **Les bornes** :
  - **par source**, 20 essais ratés en une minute (pas de poignée de main à temps, pas ce protocole, une clé qu'aucun connecteur n'a, un code faux, un TLS raté, un autre chemin) : ses connexions sont fermées sans être lues jusqu'à la fin de la minute ;
  - **par source**, 5 codes faux pendant la vie d'un code (10 minutes) : ses appairages sont refusés sans être lus pour le reste de ces 10 minutes ; le code attend toujours, une autre source peut le donner ;
  - **pour toute l'entrée**, 20 essais ratés en une minute de toutes les sources : l'appairage est fermé à tous jusqu'à la fin de la minute. Un connecteur appairé entre toujours (sa clé se lit, elle ne se devine pas) : un inconnu ne coupe jamais le réseau privé.
  - **Ce que la durée et la taille du code bornent** : au plus 20 codes faux par minute de tout Internet, soit 200 pendant les 10 minutes d'un code, contre 32⁸ = 2⁴⁰ codes : environ une chance sur 5,5 milliards. Négligeable : le code garde ses 10 minutes et ses 8 lettres.
  - Derrière un proxy non déclaré, toutes ses connexions comptent pour une seule source : déclarer le proxy (`--trust-proxy`).
- **Ni le code ni une clé privée au journal** : il dit « un code d'appairage fait pour « Acme » », « « Acme » appairé (son id, sa version) », un code faux et sa source.

### Ce qui est gardé

- **`secrets.json`** (droits 0600, voir *Le mode serveur*) : la clé privée du serveur pour les connecteurs (`connector-server-key`, faite au premier besoin), la clé publique de chaque connecteur (`connector-key-<id>`), les codes qui attendent (`connector-pairing` : le nom, la fin et la clé prépartagée de chacun, jamais le code). Un processus à la fois l'écrit (la commande et le serveur à côté).
- **`connectors.json`** (dossier des données, 0600) : chaque connecteur (id, nom, date d'appairage, connecté depuis, dernière connexion, sa version, une version refusée, son plafond tel qu'il l'a envoyé), la trace des 32 derniers retirés (nom, date, par qui, l'empreinte SHA-256 de sa clé), l'adresse de l'entrée ouverte. Jamais une clé ni un code.

### L'état de chaque connecteur

- **Son plafond**, reçu à chaque connexion et à chaque relecture de son fichier, gardé et montré tel qu'il l'écrit, ses plages d'adresses comprises ; la porte n'en prend que les règles `hôte:port` et `*.suffixe:port` (les plages ne servent qu'au connecteur, après sa résolution).
- **Son canal** : connecté (depuis quand), coupé (depuis quand), jamais connecté ; sa dernière connexion. Un serveur redémarré repart de « coupé » ; le connecteur rouvre seul. Un connecteur qui revient alors qu'un canal à lui est encore ouvert prend sa place, l'ancien fermé.
- **Sa version** : à jour ; « à mettre à jour » à deux mineures du serveur (accepté) ; « trop ancien » au-delà, ou plus récent que le serveur : le canal refusé, le connecteur le sait par le protocole, et l'état dit quoi faire (« escouade-connector update --to 2.3.0 »). Une version refusée vient d'une clé appairée : elle ne compte pas comme un essai raté.
- **Plusieurs connecteurs** (R12), un par réseau : chaque hôte de la liste d'un projet nomme le sien.

### Les commandes du serveur

| Commande | Ce qu'elle fait |
| --- | --- |
| `escouade-server connector pair <nom>` | Le code d'appairage d'un connecteur, l'adresse de l'entrée et la commande à lancer chez l'entreprise |
| `escouade-server connectors` (`list`) | Les connecteurs : id, nom, état, version, le nombre de règles de son plafond, ce qu'il faut faire de sa version ; puis les retirés |
| `escouade-server connectors remove <nom ou id>` | Retire un connecteur : sa clé effacée (il n'entre plus), sa trace gardée ; un serveur qui tourne ferme son canal dans les deux secondes |
| `escouade-server gate-hosts` | Les lignes `extra_hosts` du Compose pour les noms en boucle locale (RP-7) |

Elles marchent que le serveur tourne ou non, dans la langue de ses réglages ; un nom peut avoir des espaces (`connector pair Client d'Acme`). `connector pair` est refusé par la stratégie `servers.privateNetwork`.

### Les commandes servies à l'espace

Pour Réglages de l'espace › Réseau privé (l'interface est celle de RP-5), par l'API distante, à un poste seulement (jamais un téléphone), et **jamais par un outil MCP** (R5) :

- `private_network_status` : servi ou non, la stratégie qui l'interdit, l'adresse de l'entrée ouverte, si la porte tourne, les connecteurs et leur état, les codes qui attendent (le nom et la fin, jamais le code), les retirés ;
- `private_network_pair` (`name`) : un code, sa fin et l'adresse de l'entrée, montrés une fois à qui l'a demandé ;
- `private_network_remove` (`id`) : le connecteur retiré, « par » l'appareil qui l'a demandé ;
- `private_network_project` (`project`) : depuis RP-5, sa liste avec ce que propose son `.escouade.yml` (ses hôtes, chacun avec son connecteur, l'empreinte, si elle est acceptée) et ce que son équipe impose ;
- `private_network_accept` (`project`, `hash`, RP-5) : la liste proposée acceptée par son empreinte ;
- `private_network_set_project` (`project`, `hosts`) : la liste d'un projet, écrite dans `private-network.json`, chaque hôte mis en forme, d'un connecteur appairé, **dans son plafond connu** (hors du plafond : refusé, « seul le service informatique l'élargit, dans connector.toml ») ; vide, le projet n'atteint plus rien d'un réseau privé ; la porte la relit aussitôt ;
- `private_network_journal` : le journal de la porte, ses 1 000 dernières connexions.

### La porte branchée

- La porte demande ses connecteurs à l'entrée par le trait `Connectors` de RP-1 : leur état, leur plafond, un flux par le canal du connecteur. Un canal coupé la fait refuser aussitôt (« le réseau privé d'Acme est injoignable depuis 14:32 ») ; un connecteur retiré n'est plus connu d'elle.
- `--gate` seul (sans `--connector-listen`) garde la porte sans entrée : les connecteurs appairés y sont coupés.

### La stratégie `servers.privateNetwork`

- À `false` (voir *Réglages imposés*), **au démarrage** : ni l'entrée ni la porte (ni ses noms en boucle locale) ne s'ouvrent, et le journal le dit. `connector pair`, « Ajouter un connecteur » et `private_network_pair` sont refusés, avec qui l'impose (« Le réseau privé (l'entrée des connecteurs, la porte, l'appairage d'un connecteur) est interdit par la stratégie de ce poste (servers.privateNetwork). »).
- **Arrivée pendant que le serveur tourne** : l'entrée se ferme et tous les canaux sont coupés aussitôt ; la porte des agents déjà lancés reste, sans plus rien atteindre d'un réseau privé (leur couper ce proxy leur couperait Internet). Retirée, l'entrée se rouvre.
- Lister et retirer les connecteurs restent permis.

## Les noms en boucle locale, construits (RP-7, ESC-603)

Pour ce qui ignore les variables de proxy (Java : Maven, Gradle ; le `fetch` de Node sans `NODE_USE_ENV_PROXY` ; un programme qui ouvre ses sockets lui-même), **dans l'image du serveur seulement** : le nom d'un hôte du réseau privé mène, par le `/etc/hosts` du conteneur, à une adresse de la boucle locale où la porte écoute. Dans la crate `escouade-gate` (le module `loopback`) et `escouade-server` (`--gate-loopback`, `gate-hosts`). Ses choix sont la décision proposée `reseau-prive-rp-7-les-noms-en-boucle-loc`.

### Quand elles tournent

- **Éteintes par défaut.** `escouade-server --gate-loopback` ou `ESCOUADE_SERVER_GATE_LOOPBACK=1` (aussi `true`, `on`, `yes`) les allume, et la porte avec elles (sans `--gate`) ; la stratégie `servers.privateNetwork` à `false` les empêche comme la porte.
- **Faites pour l'image** : c'est Docker qui écrit le `/etc/hosts` du conteneur, d'après le Compose. **Hors de l'image, rien n'écrit `/etc/hosts`** (il veut root) : l'option y marche, mais aucun nom n'y mène tant que l'administrateur de la machine ne l'écrit pas lui-même.

### Le plan d'adresses

- **`127.77.0.0/16`, une adresse par nom**, tirée du nom mis en forme : les deux premiers octets de son SHA-256, ramenés à 65 024 places (`127.77.x.y`, `x` de 0 à 255, `y` de 1 à 254 : ni `.0` ni `.255`). `nexus.acme.internal` → `127.77.58.106`, `gitlab.acme.internal` → `127.77.237.168`.
- **Stable** d'un démarrage à l'autre et d'un serveur à l'autre, quels que soient les autres noms des listes, sans fichier d'état : un `extra_hosts` écrit une fois reste juste quand un hôte s'ajoute ou se retire, et le serveur redémarré écoute aux mêmes adresses.
- **Deux noms sur la même place** (une chance sur 65 024 pour une paire) : le premier par ordre alphabétique la garde, le suivant prend la place libre suivante ; le journal le dit, et `gate-hosts` donne la bonne adresse.
- Tous les ports d'un nom partagent son adresse. Une adresse écrite telle quelle dans une liste (`10.20.0.5:443`) n'a pas de nom : aucune écoute pour elle.

### Les écoutes

- **Une par hôte et port** des listes de tous les projets (`private-network.json`), sur l'adresse de son nom et **son propre port** (`127.77.58.106:443`). Elles suivent les listes, relues deux secondes au plus après un changement : un hôte retiré, son écoute est fermée ; un hôte ajouté, la sienne s'ouvre ; la porte arrêtée, toutes se ferment.
- **Un port sous 1024** veut `net.ipv4.ip_unprivileged_port_start=0` (le Compose) ; sans lui, cet hôte n'est pas écouté, et le journal dit pourquoi.
- **Les octets passent tels quels** vers le connecteur de l'hôte : la porte ne termine pas le TLS. Le client vérifie le certificat de l'hôte **de bout en bout, par le nom** qu'il a demandé (son SNI, le nom du certificat), avec l'autorité interne de l'entreprise dans son magasin ; un nom qui n'est pas celui du certificat est refusé par le client lui-même.
- **Aucun jeton** : une connexion sur la boucle locale va comme le **premier projet (par son id) dont la liste tient l'hôte**, `loopback` à la place de l'agent ; le connecteur reçoit ces deux-là dans son `open`, et son plafond tient comme pour toute connexion.
- **Les mêmes contrôles, refus et journal que la porte** : un connecteur coupé (aussitôt), un hôte hors de son plafond connu, un refus du connecteur, un connecteur non appairé, un hôte qui n'est plus dans aucune liste (« … n'est dans la liste d'aucun projet »). Il n'y a pas de proxy pour dire la phrase : la connexion est fermée sans un mot, et la raison est au journal (`loopback`).
- Une connexion d'ailleurs que la boucle locale est fermée ; les 1 024 connexions à la fois sont partagées avec la porte.

### Le Compose

Dans `deploy/docker-compose.yml` et `deploy/coolify/docker-compose.yml` :

```yaml
    environment:
      # ESCOUADE_SERVER_GATE_LOOPBACK: 1          # en commentaire dans l'exemple
    sysctls:
      - net.ipv4.ip_unprivileged_port_start=0    # actif : un sysctl du réseau du conteneur, sans capacité (cap_drop: ALL reste)
    # extra_hosts:                               # en commentaire, d'après escouade-server gate-hosts
    #   - 'nexus.acme.internal:127.77.58.106'
    #   - 'gitlab.acme.internal:127.77.237.168'
```

- **`escouade-server gate-hosts`** (dans le conteneur : `docker compose exec escouade escouade-server gate-hosts` ; sur Coolify, le Terminal de la ressource) imprime le bloc `extra_hosts` des listes du dossier des données, une ligne par nom, à coller sous le service, puis `docker compose up -d` ; sans hôte par nom, un commentaire.
- **Sans console** (EX-5, ESC-877) : Réglages de l'espace › Réseau privé montre les mêmes lignes, en lecture, dans « Les noms en boucle locale » (avec « Copier »), dès que la porte tourne, et dit si les noms en boucle locale sont allumés (`ESCOUADE_SERVER_GATE_LOOPBACK=1`) ; sans hôte par nom, il le dit. Le serveur les donne dans `private_network_status` (`loopback`, `extraHosts`), lues des listes à chaque appel ; rien ne s'y écrit depuis l'app (le Compose reste celui de Coolify).
- **Un nouvel hôte** dans une liste veut sa ligne et un redémarrage du conteneur ; l'adresse des noms déjà là ne change pas.
- Le `sysctl` n'ouvre rien seul : il permet aux process du conteneur d'écouter sous 1024 dans le réseau du conteneur, et à rien d'autre.

### La préparation d'un projet Java

La recette, pour le guide (RP-9) et l'étape de préparation d'un projet qui la veut :

- **Avec les noms en boucle locale** (l'image et ses `extra_hosts`) : rien à dire à Maven ni à Gradle pour le réseau, `https://nexus.acme.internal/repository/…` mène à la porte par le nom. Il ne faut que l'autorité interne dans le magasin de Java.
- **L'autorité interne** : une copie du magasin du JDK, l'autorité de l'entreprise ajoutée (les dépôts publics restent vérifiés) :
  `cp "$JAVA_HOME/lib/security/cacerts" "$HOME/.java/cacerts" && keytool -importcert -noprompt -alias acme-root -file acme-root.pem -keystore "$HOME/.java/cacerts" -storepass changeit` (le mot de passe par défaut du JDK, qui ne protège rien : le magasin n'a que des certificats publics) ; puis, pour Maven, `MAVEN_OPTS="-Djavax.net.ssl.trustStore=$HOME/.java/cacerts -Djavax.net.ssl.trustStorePassword=changeit"` dans `~/.mavenrc`, et pour Gradle `systemProp.javax.net.ssl.trustStore=…` et `systemProp.javax.net.ssl.trustStorePassword=changeit` dans `$GRADLE_USER_HOME/gradle.properties` (`HOME` est `/data` dans l'image).
- **Sans les noms en boucle locale** (hors de l'image) : la porte comme proxy de Maven et de Gradle, lue de `HTTPS_PROXY` (`http://<jeton>:escouade@127.0.0.1:P`) par l'étape de préparation, qui l'écrit à chaque démarrage du serveur (le port et le jeton changent) : un `<proxy>` de `settings.xml` (`<host>127.0.0.1</host>`, `<port>P</port>`, `<username>` le jeton, `<nonProxyHosts>127.0.0.1|localhost</nonProxyHosts>`), ou `systemProp.https.proxyHost`, `systemProp.https.proxyPort`, `systemProp.https.proxyUser` dans `gradle.properties`, avec `-Djdk.http.auth.tunneling.disabledSchemes=` (Java refuse sinon l'authentification Basic d'un `CONNECT`). Le jeton est celui du projet, pas un secret à garder (il ne vaut que sur ce serveur, tant qu'il tourne), mais il n'a rien à faire dans un dépôt : ces fichiers restent hors du worktree.

### Les essais

Rust (`cargo nextest run -p escouade-gate`, `tests/loopback.rs`, et `privatenet_tests.rs` côté cœur) contre un faux connecteur et un hôte TLS de test (une autorité faite dans le test) : un client qui ignore les proxys ouvre sa socket lui-même vers l'adresse du nom et parle TLS de bout en bout, le certificat vérifié par le nom (un autre nom refusé par le client) ; les adresses stables d'un démarrage à l'autre ; un hôte retiré de la liste n'est plus écouté, un nouveau l'est ; un connecteur coupé et un hôte hors du plafond refusés, au journal ; l'option, la variable et `gate-hosts` ; les Compose (`scripts/server-deploy.test.ts`), et aucun code qui écrive `/etc/hosts`. Faute de JDK sur la machine de l'essai, le client est en Rust (`tokio-rustls`) ; le client Java de bout en bout est celui de RP-8. Sous macOS, `127.77.0.0/16` n'est pas sur la boucle sans alias : ces essais y passent en le disant.

## Le connecteur

- **Le tunnel** : une WebSocket sur TLS, sortante, vers l'entrée des connecteurs du serveur, à travers le proxy de l'entreprise s'il y en a un ; à l'intérieur, Noise, que le proxy ne peut ni lire ni imiter ; des flux « ouvre `hôte:port` ».
- **L'appairage** : Réglages de l'espace › Réseau privé › « Ajouter un connecteur » (ou `escouade-server connector pair`) donne un code (8 lettres, 10 minutes, une fois) et l'adresse de l'entrée ; comme celui d'un appareil, un code faux ne l'annule pas et les essais sont bornés par source et en tout (*L'entrée des connecteurs, construite*). Le service informatique lance `escouade-connector pair <adresse> <code>`. Ni le code ni une clé privée au journal. Retirer un connecteur, d'un côté ou de l'autre, ferme son canal.
- **Deux listes** : le plafond, dans `connector.toml`, et la liste d'un projet, au serveur (R4, R5).
- **Les contrôles** : nom et port dans le plafond après mise en forme ; adresse littérale refusée sauf écrite dans le plafond ; jamais la boucle, le lien local, les métadonnées d'un cloud ni la machine du connecteur ; 256 flux, 32 ouvertures par seconde, 10 minutes de silence.
- **L'agent l'emprunte sans le savoir** (R6, *La porte, construite*). Le reste d'Internet sort comme avant.
- **Les refus** sont lisibles par l'agent : « gitlab.acme.internal:22 n'est pas dans la liste du projet Démo », « … n'est pas permis par le connecteur d'Acme », « le réseau privé d'Acme est injoignable depuis 14:32 ».
- **La coupure** : le connecteur se reconnecte seul ; pendant la coupure, la porte refuse aussitôt ; les flux ouverts sont fermés, sans reprise. Un connecteur coupé depuis 10 minutes dont un projet a besoin fait une demande dans la boîte « À toi ».
- **Où il tourne** (R9) : un service systemd sous Linux (x64, arm64), un service Windows (x64), ou son image pour Docker et Kubernetes ; il se construit pour macOS, sans service (*La distribution et la mise à jour du connecteur, construites*).
- **Ce que voit Escouade, l'éditeur** : rien ; aucun relais à lui, aucune télémétrie. Le serveur voit les noms, ports, octets et durées, pas le contenu chiffré de bout en bout.

## Le protocole (RP-2, fait)

La crate `crates/escouade-connector-proto`, partagée par `escouade-server` (RP-1, RP-4) et `escouade-connector` (RP-3), sans rien du cœur ni de Tauri. Sa forme exacte est la décision proposée `reseau-prive-rp-2-la-forme-du-protocole`.

- **Le transport** : `wss://<serveur>:<port C>/connector`, ouvert par le connecteur, directement ou par le proxy de l'entreprise (`CONNECT`, authentification Basic seulement ; `HTTPS_PROXY` et `NO_PROXY` du connecteur, `http://` seulement). Le TLS est vérifié par les autorités du système, celles de Mozilla et un **fichier d'autorités en plus** (celle d'une inspection TLS). Un autre chemin que `/connector` (et `/connector/pair`, l'appairage) répond 404. Le certificat ne dit pas qui est le serveur : Noise le dit.
- **La poignée de main** : `Noise_IK_25519_ChaChaPoly_BLAKE2s`, dans les deux premiers messages de la WebSocket. Le connecteur y donne sa version ; le serveur lit sa clé et, **sans clé connue, ferme sans rien répondre** (ni message ni fermeture WebSocket) ; il compte alors un essai raté pour les bornes de l'entrée (RP-4), comme un message qui n'est pas de ce protocole ou une poignée de main qui ne vient pas en 10 s. Une clé changée, d'un côté ou de l'autre, est refusée de la même façon. Une inspection TLS ne lit que la demande de WebSocket, puis du Noise.
- **L'appairage** : `Noise_XXpsk0_25519_ChaChaPoly_BLAKE2s` sur `/connector/pair` (le module `pairing`, ESC-599 et ESC-600), la clé prépartagée tirée du code ; quatre messages, le dernier du serveur dit « appairé » ou « refusé » avec la raison.
- **Les versions** : le serveur dit la sienne et son verdict dans sa réponse. Sa mineure ou celle d'avant : acceptée ; deux mineures d'avant : acceptée, « à mettre à jour » ; plus vieille, ou un autre majeur : « trop ancien », refusée ; **plus récente que le serveur : refusée aussi**, c'est le serveur qu'il faut mettre à jour. Le connecteur refusé reçoit les versions acceptées et dit quoi faire (« escouade-connector update --to 2.3.0 », ou « mettez escouade-server à jour »). Une version refusée vient d'une clé appairée : elle ne compte pas comme un essai raté.
- **Les trames** : `open {id, hôte, port, agent, projet}` (du serveur), `opened {id}` et `refused {id, raison}` (du connecteur, la raison lisible avec un code : non permis, non résolu, injoignable, bornes, arrêt), `data {id, octets}` (une `data` vide clôt un sens, comme le FIN de TCP), `close {id}` (le flux est fini dans les deux sens), `window {id, incrément}`, `ping`, `pong`, et le **plafond** envoyé par le connecteur à chaque connexion, et de nouveau quand il relit son fichier.
- **Le contrôle de débit** : chaque flux a une fenêtre de 256 Kio dans chaque sens, rendue à mesure que le lecteur lit ; un flux lent n'arrête que lui (un `git clone` lent ne bloque pas un `npm install`). Un pair qui dépasse sa fenêtre est coupé.
- **La vie** : un `ping` toutes les 15 s, des deux côtés ; rien reçu pendant 45 s, le canal est coupé et tous ses flux fermés. Le connecteur rouvre après 250 ms, 500 ms, 1 s, 2 s, 4 s, puis toutes les 5 s.
- **Les bornes**, réglables par l'appelant : une trame de 64 Kio au plus (32 Kio au moins), 256 flux ouverts, 32 ouvertures demandées par seconde (refusées comprises), un flux muet fermé après 10 min ; au-delà, l'ouverture est refusée (`bornes`), ou le canal coupé pour une trame trop grande.
- **L'appairage** (ajouté par RP-3, ESC-599, le module `pairing`, pris tel quel par RP-4) : sur le même port, au chemin de l'entrée suivi de `/pair` (`wss://…:8443/connector/pair`). Une poignée de main `Noise_XXpsk0_25519_ChaChaPoly_BLAKE2s` dont la clé prépartagée est tirée du code mis en forme (majuscules, sans tiret ni blanc ; BLAKE2s-256 de `escouade-connector-pair/1` suivi du code) : **le code ne passe jamais**, même sous une inspection TLS, et le serveur peut n'en garder que cette clé. Les trois messages de XX (le premier porte la version du connecteur, le deuxième le verdict du serveur), puis un quatrième du serveur, chiffré : appairé, ou refusé avec sa raison. Un code faux (ou aucun en attente) ne déchiffre pas le premier message : le serveur ferme sans un mot, et compte un essai raté. Une version refusée l'est par le quatrième message, avec ce qu'il faut faire, sans consommer le code. Chaque côté prouve qu'il tient la clé privée de la clé publique qu'il donne.
- **Les essais** : des vecteurs de test (chaque trame, octet par octet), la poignée de main avec des clés faites dans les tests, un faux proxy d'entreprise et une fausse inspection TLS en local, deux flux dont un lent, le temps simulé pour le ping et la coupure ; deux cibles de fuzzing dans `fuzz/` (`connector-frames`, `connector-handshake`) ; l'appairage (bon code parmi plusieurs, code faux, aucun en attente, version refusée, refus du serveur, silence).

## Le connecteur, construit (RP-3, ESC-599)

Le programme `escouade-connector`, la crate `crates/escouade-connector`, en Rust, sans rien du cœur ni de Tauri (le protocole, `tokio`, `rustls`, `serde`, TOML ; pour sa mise à jour, `minisign-verify`, `tar`, `flate2` ; sous Windows, `windows-service`). Sa version est celle de l'app (`scripts/version.mjs`) : c'est elle que le serveur juge. Sa distribution, ses services et sa mise à jour sont ceux de RP-6 (*La distribution et la mise à jour du connecteur, construites*, plus bas). Ses textes (commandes, journal, raisons des refus) sont en anglais, comme ceux du protocole ; la porte les met entre parenthèses dans ses propres phrases. Les choix de ce ticket sont la décision proposée `reseau-prive-rp-3-le-connecteur-connecto`.

### `connector.toml`

Écrit par le service informatique (`--config`, `ESCOUADE_CONNECTOR_CONFIG`, sinon `/etc/escouade-connector/connector.toml`, ou `%ProgramData%\escouade-connector\connector.toml` sous Windows) :

```toml
server = "wss://escouade.exemple.fr:8443/connector"     # facultatif : pair le donne aussi
proxy = "http://it:motdepasse@proxy.acme.internal:3128"  # facultatif : sinon HTTPS_PROXY et NO_PROXY ; http:// et Basic seulement
authorities = "/etc/escouade-connector/acme-root.pem"    # autorités en plus (l'inspection TLS)
allow = ["gitlab.acme.internal:22", "*.npm.acme.internal:443", "10.20.1.5:8443"]   # le plafond
ranges = ["10.20.0.0/16"]                                # facultatif : toute adresse jointe y est
auto_update = false                                      # la mise à jour automatique (RP-6), à la main par défaut
[limits]
max_streams = 256        # de 1 à 4 096
opens_per_second = 32    # de 1 à 1 024
idle_minutes = 10        # de 1 à 1 440
```

- **Une clé inconnue est une erreur** (une faute de frappe ne passe pas pour une règle oubliée), comme une règle illisible (`gitlab` sans port, `*.internal:22` sous un nom d'un seul mot, une plage dont les bits passent sa longueur), avec sa ligne ; jamais le mot de passe du proxy dans le message.
- **Une règle** : `hôte:port` ; `*.suffixe:port` pour chaque nom sous le suffixe, pas le suffixe lui-même ; une adresse écrite telle quelle (`10.20.1.5:8443`, `[fd00::5]:22`), seule façon de permettre une adresse. Les hôtes sont mis en forme comme à la porte : minuscules, sans point final, nom international en `xn--`, IPv6 sans crochets, IPv4 dans IPv6 lue comme IPv4.
- **Relu à chaud**, toutes les 2 s : le changement est dit au journal (ce qui a été ajouté et retiré du plafond, les bornes, `auto_update`) ; le plafond est renvoyé au serveur ; un flux ouvert que le nouveau plafond (ou ses plages) ne permet plus est **fermé**, dit au journal ; un autre serveur, proxy ou fichier d'autorités rouvre le canal ; les nouvelles bornes de flux et d'ouvertures valent aussitôt, le silence à la prochaine connexion. Un fichier qui ne se lit plus : dit au journal, et le dernier lu est gardé. Au démarrage, un fichier illisible arrête le programme avec son erreur.
- **Le plafond envoyé au serveur** : ses règles mises en forme, puis ses plages, sans port (`10.20.0.0/16`), pour que l'interface les montre.
- **Sous systemd**, ce fichier est lisible par tous les comptes de la machine : le mot de passe d'un proxy va plutôt dans `/etc/escouade-connector/proxy.env` (`HTTPS_PROXY=…`, mode 0600, lu par systemd seul).

### Les commandes

- **`pair <adresse> <code>`** (ou `-` pour lire le code sur l'entrée standard, hors de la liste des process) : refuse s'il est déjà appairé, ou si `connector.toml` nomme un autre serveur ; fait une nouvelle paire de clés, s'appaire (le proxy et les autorités de `connector.toml`), et ne garde les clés qu'une fois le serveur d'accord. Il dit l'adresse, la clé publique du serveur et la sienne ; jamais le code. Un code faux : « the code is wrong, expired or already used (ask a new one) ». Lancé par root dans le dossier d'état du service (`sudo escouade-connector pair`), ses fichiers sont donnés au propriétaire du dossier.
- **`unpair`** : écrit des zéros sur la clé privée, puis efface les deux fichiers. Le serveur garde le connecteur jusqu'à ce qu'il soit retiré de l'espace ; sans sa clé, rien ne passe.
- **`run`** : le service, le journal sur la sortie standard ; il s'arrête proprement sur Ctrl+C et, sous Unix, SIGTERM (le canal fermé, les flux fermés). Arrêté pour une mise à jour automatique, il sort avec le code 75.
- **`check`** : pour chaque règle du plafond, la résolution, les contrôles et une connexion, comme un `open` : « ok gitlab.acme.internal:22: … answers at 10.20.1.5:22 (12 ms) », ou la raison (non résolu, une adresse jamais jointe, ne répond pas) ; un motif est dit, pas essayé. Il dit aussi s'il est appairé. Code de sortie 1 si un hôte ne répond pas.
- **`update [--to X.Y.Z] [--check]`**, **`apply-update`**, et sous Windows **`install`** et **`uninstall [--purge]`** : voir *La distribution et la mise à jour du connecteur, construites*.
- **`version`**, et `--state <dossier>` pour le dossier des clés.

### Ce qu'il garde

Dans son dossier d'état (`--state`, sinon `$STATE_DIRECTORY` de systemd, `/var/lib/escouade-connector`, ou `%ProgramData%\escouade-connector`) : `connector.key`, la clé privée, en mode `0600` dans un dossier `0700` sous Unix, **scellée par DPAPI pour la machine** sous Windows (RP-6 : `pair`, lancé par un administrateur, scelle ce que le service sous LocalService ouvre ; le dossier n'est ouvert qu'à SYSTEM, aux administrateurs et à LocalService) ; `paired.toml`, l'adresse du serveur, sa clé publique et la sienne ; avec la mise à jour automatique seulement, `update/` (le fichier téléchargé et sa signature, le temps de le poser) et `update-tried` (la version pour laquelle le service s'est arrêté). Rien d'autre. Une clé privée qui n'est pas celle que dit `paired.toml` est refusée (« pair again ») ; une clé scellée pour un compte avant RP-6 s'ouvre encore pour ce compte.

### Les contrôles de chaque `open`

Dans cet ordre, chaque refus revenant au serveur avec le code du protocole et sa raison :

1. **Les bornes** : plus de `max_streams` flux à la fois, ou plus de `opens_per_second` ouvertures dans la seconde (refusées comprises) : refusé (`bornes`). Le protocole garde au-dessus ses propres limites dures (4 096 flux, 1 024 par seconde).
2. **Le plafond**, après mise en forme : un nom hors du plafond, refusé ; une adresse littérale que le plafond n'écrit pas telle quelle, refusée (« an address the ceiling of this connector does not write »).
3. **Une seule résolution**, par le DNS de la machine (10 s au plus) : un nom inconnu, refusé (`non résolu`).
4. **Chaque adresse résolue vérifiée**, et celle qui est écrite aussi : jamais la boucle (`127.0.0.0/8`, `::1`), le lien local (`169.254.0.0/16`, `fe80::/10`), les métadonnées connues d'un cloud (`169.254.169.254`, `100.100.100.200`, `fd00:ec2::254`), l'adresse non précisée, la diffusion ou le multicast, une adresse de la machine du connecteur (reconnue parce qu'une socket peut s'y lier, sans écouter), ni une adresse hors des plages ; les formes cachées (IPv4 dans IPv6, NAT64 `64:ff9b::/96`) sont lues comme l'IPv4 qu'elles portent. Les adresses interdites sont écartées et dites au journal ; s'il n'en reste aucune, refusé.
5. **L'adresse vérifiée est jointe telle quelle** (10 s au plus, la première qui répond), sans seconde résolution : un DNS qui change sa réponse (le *rebinding*) ne fait rien joindre d'autre que ce qui a été vérifié. Rien ne répond : refusé (`injoignable`).

### La reconnexion

- Au calendrier du protocole : 250 ms, 500 ms, 1 s, 2 s, 4 s, puis toutes les 5 s ; de nouveau 250 ms une fois un canal ouvert puis coupé. À la coupure, les flux ouverts sont fermés, sans reprise.
- **Un serveur qui ne connaît plus le connecteur** (retiré de l'espace) ou **qui refuse sa version** : dit au journal avec ce qu'il faut faire (« unpair, then pair again with a new code », « escouade-connector update --to … », « update escouade-server »), et réessayé **toutes les 60 s** seulement (chaque essai compte comme un essai raté au serveur). Une version « à mettre à jour » est acceptée et dite.
- **Non appairé** : dit une fois, rien n'est essayé ; `pair` lancé à côté du service est vu dans les 2 s (le canal s'ouvre), `unpair` aussi (le canal est fermé). Un `server` de `connector.toml` qui n'est pas celui de l'appairage : dit, rien n'est essayé tant qu'il ne change pas.

### Le journal

Une ligne JSON par événement sur la sortie standard (journald sous systemd, les journaux d'un conteneur), ou dans l'Observateur d'événements pour le service Windows, avec `time` (UTC, RFC 3339) et `event` :

- **`allowed`** (à l'ouverture : hôte, port, adresse jointe, agent et projet annoncés par le serveur, les adresses écartées), **`closed`** (à la fin : les mêmes, `bytes_to_host`, `bytes_from_host`, `duration_ms`, et la raison d'une fermeture par le connecteur), **`refused`** (hôte, port, agent, projet, `code` — `not-allowed`, `unresolved`, `unreachable`, `limits` —, la raison) ;
- la vie du service : `started`, `connected` (le serveur, sa version, le verdict, le plafond), `outdated`, `unreachable`, `cut`, `not-known`, `version-refused`, `not-paired`, `paired`, `server-mismatch`, `config-reloaded`, `config-error`, `state-error`, `auto-update`, `stopped` ;
- la mise à jour (RP-6) : `update-checked`, `update-error`, `update-staged`, `update-waits` (le nombre de flux ouverts), `update-restart`, `update-applied`, `update-took`, `update-did-not-take`.
- **Jamais le contenu, ni le code d'appairage, ni une clé privée** : aucun événement ne les porte, et en dernier garde le journal remplace par `held-back` toute ligne qui contiendrait la clé privée.

### Ce qu'il ne fait pas

Il n'écoute sur aucun port (aucune socket à l'écoute dans son code) ; il ne se connecte qu'à son serveur (et au proxy de l'entreprise), aux hôtes de son plafond et, **seulement si on le lui demande** (`update`, `auto_update = true`), aux releases d'Escouade ; ni UDP ni ICMP ; aucune télémétrie.

### Les essais

Rust (`cargo nextest run -p escouade-connector`, une quarantaine) : un faux serveur en mémoire et un faux serveur en TLS réel sur 127.0.0.1 (une autorité faite dans le test), des hôtes d'écho sur 127.0.0.1 (la boucle permise par une option des tests seulement, jamais par `connector.toml` ni la ligne de commande), un faux DNS qui change de réponse ; les refus (métadonnées, lien local en IPv4, IPv6 et IPv4 dans IPv6, boucle par défaut, adresse littérale, hors plage, la machine du connecteur, nom inconnu, bornes), le rebinding, le plafond relu à chaud, `check`, la reconnexion en temps simulé, la coupure, les versions, `pair` puis `run` de bout en bout, et aucun code ni clé dans le journal, dans ce que dit `pair` ni dans un fichier autre que la clé.

## La distribution et la mise à jour du connecteur, construites (RP-6, ESC-602)

Ses choix sont la décision proposée `reseau-prive-rp-6-la-distribution-le-ser`.

### Ce que la release publie

Le job `connector` du workflow de release, sur un runner de chaque système, à chaque tag (`vX.Y.Z`), le connecteur à la version du tag :

| Fichier | Pour |
| --- | --- |
| `escouade-connector-<version>-linux-x64.tar.gz`, `…-linux-arm64.tar.gz` | Linux, un programme statique (`musl`, environ 4 Mo), avec la licence, `connector.example.toml` et l'unité systemd |
| `escouade-connector-<version>-windows-x64.exe` | Windows, signé par Azure Artifact Signing comme l'app (un éditeur, un horodatage) |
| `escouade-connector-<version>-macos-arm64.tar.gz`, `…-macos-x64.tar.gz` | macOS : le programme seul, sans service ni signature d'Apple |
| `<fichier>.sha256`, `<fichier>.sig` | La SHA-256 de chacun, et sa signature par la clé de l'updater (celle de l'app et d'`escouade-server`), dont le commentaire de confiance nomme le fichier |
| `escouade-connector.json` | Sa version (`{"version": "X.Y.Z"}`), lue par `update` et la mise à jour automatique |
| `install-connector.sh` | L'installation sous Linux |

- **L'image** `ghcr.io/guillaume-gagnaire/escouade/escouade-connector`, pour `linux/amd64` et `linux/arm64` : distroless (le programme statique seul sur une base vide, `FROM scratch`), sans shell, l'utilisateur `65532:65532`, pensée pour un système de fichiers en lecture seule, sans capacité ni nouveaux privilèges, ses clés dans le volume `/var/lib/escouade-connector`. Chaque architecture est poussée par son empreinte seule ; une fois la release publiée, l'index des deux est étiqueté (la version, `latest` pour une version stable, `beta` pour une bêta) et attesté, comme les images des serveurs (`gh attestation verify oci://…:<version>`).
- **Les attestations de provenance** de chaque fichier de la release (les archives, l'`.exe`, les SHA-256, `install-connector.sh`) sont faites par le job `attest` avec les autres, après la publication, et vérifiées comme un utilisateur le ferait (`gh attestation verify`).
- **La release attend le connecteur** : elle n'est publiée qu'une fois ses fichiers montés. Les jobs ne lisent que les secrets du dépôt (la clé de l'updater, le compte d'Artifact Signing, le jeton du registre) ; aucun secret n'est écrit.
- **Un Compose et un manifeste Kubernetes** d'exemple (`deploy/connector/docker-compose.yml`, `kubernetes.yml`) : lecture seule, toutes capacités retirées, sans nouveaux privilèges, aucun port publié, une seule réplique (une paire de clés, un connecteur), `connector.toml` monté en lecture seule. L'appairage : `docker compose run --rm connector pair <adresse> <code>`, `kubectl exec … escouade-connector pair …`.

### Linux : `install-connector.sh` et le service systemd

- `sudo sh install-connector.sh [--version X.Y.Z]` : télécharge l'archive de la machine (x64 ou arm64), vérifie sa SHA-256 et sa signature (par `minisign`, sinon `openssl` 3), pose le programme dans `/usr/local/bin/escouade-connector` (l'ancien gardé en `.old`), l'unité dans `/etc/systemd/system/escouade-connector.service` et un `connector.toml` d'exemple s'il n'y en a pas. **Rien n'est activé ni lancé avant l'appairage** : il dit les étapes (écrire le plafond, `sudo escouade-connector pair <adresse> <code>`, `sudo escouade-connector check`, `sudo systemctl enable --now escouade-connector`). Relancé, il ne change que ce qui diffère (une autre version : le service, s'il tourne, est relancé). `--uninstall` retire le service et le programme et garde `connector.toml` et la clé ; `--uninstall --purge` les retire aussi (des zéros sur la clé d'abord).
- **L'unité** : un compte à lui fait par systemd, sans shell ni dossier personnel (`DynamicUser=yes`), son dossier d'état à lui (`StateDirectory`, 0700) ; `ProtectSystem=strict`, `ProtectHome=yes`, `PrivateTmp`, `PrivateDevices`, `NoNewPrivileges=yes`, `CapabilityBoundingSet=` et `AmbientCapabilities=` vides, `RestrictAddressFamilies=AF_INET AF_INET6` (ni socket Unix, ni brute, ni netlink), les espaces de noms, le temps réel, le SUID, la mémoire écrite et exécutable interdits, le noyau et `/proc` cachés, un filtre d'appels système (`@system-service`, sans `@privileged` ni `@resources`) ; `systemd-analyze security` l'estime à 1,2 (« OK »). `Restart=always` : relancé après un arrêt pour une mise à jour.

### Windows : le service

- `escouade-connector install`, dans une console d'administrateur : copie le programme dans `%ProgramFiles%\escouade-connector`, fait le service `escouade-connector` sous `NT AUTHORITY\LocalService`, démarré au démarrage de la machine, relancé 5 s après un échec (trois fois, le compte remis à zéro après un jour), et la source `escouade-connector` de l'Observateur d'événements (Journaux Windows › Application), où va son journal (un avertissement pour un refus ou une erreur). Il donne `%ProgramData%\escouade-connector` (la clé, `connector.toml`) à SYSTEM, aux administrateurs et à LocalService seuls (par leurs SID). Il ne le démarre pas : `escouade-connector pair <adresse> <code>` d'abord, puis `sc start escouade-connector`.
- `escouade-connector uninstall` retire le service, sa source et le programme, et garde l'état ; `--purge` retire aussi la clé (des zéros d'abord) et `connector.toml`.
- Un `.msi` (Intune, GPO) viendra si un service informatique le demande.

### La mise à jour à la main

`escouade-connector update [--to X.Y.Z] [--check]`, lancé par root ou un administrateur :

- la version d'`escouade-connector.json` (ou celle de `--to`) ; **jamais une plus ancienne que la sienne** (« … is older than this program: nothing is changed ») ; la sienne : « up to date » ; `--check` dit la version disponible et ne change rien ;
- le fichier de son système et sa signature téléchargés par le proxy et les autorités de `connector.toml` (HTTPS seulement, les redirections des releases suivies) ; **la signature vérifiée avant de rien toucher**, son commentaire de confiance devant nommer ce fichier : un fichier changé, signé par une autre clé, ou le fichier signé d'une autre version servi sous ce nom est refusé, rien n'est changé ;
- le programme posé à la place de celui qui tourne, **l'ancien gardé en `escouade-connector.old`** (`escouade-connector.exe.old`), puis **le service relancé** (`systemctl restart escouade-connector` s'il tourne ; le service Windows arrêté puis démarré) ; sans service, il dit de relancer le programme.
- **Dans l'image**, `update` refuse : une nouvelle image est la mise à jour (`docker compose pull && docker compose up -d`).

### La mise à jour automatique

Avec `auto_update = true` dans `connector.toml` (relu à chaud), hors de l'image :

- le service lit `escouade-connector.json` **10 minutes après son démarrage, puis une fois par jour**, par le proxy de `connector.toml` ; une version plus récente est téléchargée, sa signature vérifiée, et posée dans `update/` de son dossier d'état (`update-staged`). Une signature refusée ou une erreur est dite (`update-error`) et réessayée le lendemain.
- **Il ne se met à jour que sans flux ouvert** : tant qu'un flux d'un agent est ouvert (un `git clone`, un `npm install`), il attend (`update-waits`, avec le nombre de flux) ; dès qu'il n'y en a plus, il s'arrête (`update-restart`, code 75) et son superviseur le relance sur le nouveau programme.
- **Sous systemd**, le service ne peut pas écrire son programme (`ProtectSystem=strict`) : `ExecStartPre=+escouade-connector apply-update`, avec les droits de root et hors du bac à sable, **vérifie de nouveau la signature** du fichier posé (le dossier d'état est celui du service : ce qui s'y trouve ne vaut rien sans elle) et sa version, plus récente que celle du programme, puis le pose, l'ancien gardé en `.old`. Rien de posé, rien de fait ; un fichier refusé est effacé ; cette étape ne fait jamais échouer le démarrage.
- **Sous Windows**, le service pose lui-même le fichier vérifié à son démarrage suivant (le dossier de son programme est modifiable par LocalService), puis s'arrête pour être relancé par Windows sur le nouveau programme.
- **Une version qui ne prend pas** (le programme relancé dit encore l'ancienne version) est dite (`update-did-not-take`) et n'est plus jamais retentée d'elle-même : pas de boucle de redémarrages ; `update` la remet d'aplomb. Celle qui prend est dite (`update-took`).

### Les essais

- **Rust** (`tests/update.rs`, avec une clé de test et des signatures faites comme celles de minisign et du signataire de Tauri) : signature bonne (posée, l'ancien en `.old`), mauvaise (un fichier changé, une autre clé, le fichier d'une autre version renommé : rien de changé), version plus vieille refusée (publiée ou nommée, rien de téléchargé), `--check`, le fichier posé revérifié avant d'être mis en place (changé : effacé), le mode automatique qui attend la fin d'un flux ouvert puis s'arrête, qui ne lit rien quand `auto_update = false`, une version qui n'a pas pris, et le vrai client HTTPS par une redirection, une autorité de test et un corps découpé.
- **systemd dans un conteneur** (`scripts/connector-install-container.sh`, une Debian dont systemd est le PID 1, qui lance `scripts/connector-install-test.sh` comme `server-install-test.sh` pour le serveur) : une fausse release sur 127.0.0.1 signée par une clé du test ; l'installation, l'unité durcie lue par `systemctl show`, rien de lancé avant l'appairage, une archive changée refusée ; le service lancé sous un compte à lui sans capacité ni nouveaux privilèges, l'état écrit par root avant le premier démarrage devenu le sien ; `update` (`--check`, plus vieille, changée, puis posée et le service relancé par systemd) ; la mise à jour automatique (posée, arrêtée au repos, mise en place par `ExecStartPre=+`, relancée, jamais en boucle) ; la désinstallation. Passé dans podman et sous le systemd de WSL.
- **L'image** (`scripts/connector-image-test.sh`) : lecture seule, sans capacité ni réseau, sa version, sans shell, `65532`, `update` refusé, l'attente de l'appairage dite, l'arrêt propre au SIGTERM.
- **Le service Windows** (`scripts/connector-service-test.ps1`, dans la CI, en administrateur) : `install`, le compte LocalService, les droits du dossier, les actions d'échec, le journal dans l'Observateur d'événements, l'arrêt propre, `uninstall --purge`.
- **La release** : `scripts/connector-deploy.test.ts` (les jobs, les signatures, l'image, l'unité) et `actionlint` des workflows ; une release « à blanc » par `scripts/connector-release.sh` avec une clé jetable (rien de publié).

## L'interface, construite (RP-5, ESC-601)

Dans le client de bureau, sur la fenêtre d'un **espace serveur** seulement (sur « Ce poste », ni l'une ni l'autre page n'est dans la barre des réglages). Tout passe par les commandes servies à l'espace (*L'entrée des connecteurs, construite*), à un poste seulement, **jamais par un outil MCP** (R5). Les choix d'interface de ce ticket sont la décision proposée `reseau-prive-rp-5-l-interface-du-reseau`.

### Réglages de l'espace › Réseau privé

Une page d'Escouade (icône de la prise), après Téléphone : « Réseau privé », « Les connecteurs qui ouvrent aux agents de ce serveur le réseau d'une entreprise : leur état, leur plafond, leur appairage et le journal de la porte. ». Elle se relit toutes les 5 s tant qu'elle est ouverte.

- **La stratégie `servers.privateNetwork` à `false`** : la page ne dit que pourquoi, la phrase du cœur (« Le réseau privé (l'entrée des connecteurs, la porte, l'appairage d'un connecteur) est interdit par la stratégie de ce poste (servers.privateNetwork). »), et rien d'autre.
- **En tête** : ce que fait un connecteur, puis **la limite dite en clair**, dans un encadré « Une consigne, pas une cloison » : la liste d'un projet est une consigne donnée à ses agents (ils partagent un compte, un agent détourné peut ignorer ses variables ou se présenter pour un autre projet), ce qui tient est le plafond du connecteur ; et le connecteur borne l'entrée dans le réseau de l'entreprise, **pas la sortie du serveur vers Internet** (R11). Puis l'adresse de l'entrée ouverte ; un serveur qui ne sert pas de réseau privé le dit (« lance escouade-server avec --connector-listen »), une porte qui ne tourne pas aussi.
- **Les connecteurs**, un par ligne (R12) : une pastille (verte connecté, rouge coupé, grise jamais connecté), le nom, « Connecté depuis … », « Coupé depuis … » ou « Jamais connecté », la version (« version 2.1.0 », « version inconnue ») et, quand elle n'est pas à jour, « à mettre à jour », « trop ancien » ou « plus récent que le serveur » avec ce qu'il faut faire (la phrase du connecteur, en anglais : « escouade-connector update --to 2.3.0 ») ; la date d'appairage et la dernière connexion ; **son plafond** tel qu'il l'a envoyé, ses règles en pastilles (`gitlab.acme.internal:22`, `*.npm.acme.internal:443`) et ses plages d'adresses (« plages d'adresses permises : 10.20.0.0/16 »), ou « Pas encore reçu : il arrive à sa première connexion. ».
- **« Retirer »** sur chaque ligne demande une confirmation sur place (« Retirer le connecteur « Acme » ? » : sa clé ne vaut plus rien, son canal est fermé aussitôt, les projets qui passent par lui n'atteignent plus ce réseau, il faudra un nouveau code pour le remettre), avec « Annuler » et « Retirer ». Les retirés sont repliés sous « Retirés (n) », chacun avec sa date et qui l'a retiré.
- **« Ajouter un connecteur »** : un nom (1 à 64 caractères, « Acme »), « Créer le code », puis le **code de 8 lettres** en grand, « valable encore 9:58, une seule fois » (le compte à rebours des 10 minutes, à la seconde), **la commande à lancer chez l'entreprise**, `escouade-connector pair <adresse de l'entrée> <code>`, avec « Copier la commande », et « Il n'est montré qu'ici, une fois : Escouade ne le garde pas. ». Le code n'est gardé que dans la page, jamais dans un fichier, le stockage du navigateur ni le journal ; il part quand le connecteur de ce nom est appairé (« « Acme » est appairé. »), quand la page se ferme, et à son expiration (« Ce code a expiré : crée-en un autre. »). Un code qui attend pour un autre nom est dit, sans le code (« Un code attend pour « Client » jusqu'à 14:42. »). Un serveur qui ne connaît pas l'adresse de son entrée le dit (`--connector-url`).
- **Le journal** (R8) : les 1 000 dernières connexions des agents par la porte (`private_network_journal`), la plus récente d'abord, 200 montrées : l'heure, `hôte:port`, le projet et qui a demandé (l'agent par son nom, « un terminal », « un lancement », « git d'Escouade »), la route (« par Acme », « directe », « par le proxy », « refusée »), les octets dans chaque sens d'une connexion permise, et **la raison d'un refus telle que la porte la donne** (« wiki.acme.internal:443 n'est pas dans la liste du projet Démo », « … n'est pas permis par le connecteur d'Acme (…) », « le réseau privé d'Acme est injoignable depuis 14:32 »), en rouge. Il se filtre : « Toutes », « Permises », « Refusées » ; des mots cherchés dans l'hôte, le nom ou l'id du projet, l'agent et la raison ; un connecteur, dès qu'il y en a deux. « Relire » le relit. Jamais ce qui passe ni un jeton ; il repart de zéro au redémarrage du serveur.

### Réglages du projet › Réseau privé

Une page de chaque projet (icône de la prise), entre Équipe et Confidentialité : « Réseau privé », « Les hôtes du réseau d'une entreprise que ce projet atteint, dans le plafond de chaque connecteur ».

- **En tête**, le même encadré « Une consigne, pas une cloison » et la sortie vers Internet (R11).
- **Un groupe par connecteur**, « Les hôtes de Acme », sous « Les hôtes que le connecteur laisse passer, écrits par le service informatique dans connector.toml. Ce serveur ne peut pas l'élargir. » :
  - chaque règle exacte de son plafond est une case (`gitlab.acme.internal:22`), cochée si le projet l'atteint ;
  - chaque motif (`*.npm.acme.internal:443`) a un champ « Un nom sous *.npm.acme.internal, port 443 » et « Ajouter » : un nom qui n'est pas sous le suffixe est refusé sur place (« « evil.example.com » n'est pas un nom sous npm.acme.internal. »), sans rien envoyer ; le nom ajouté devient une case du groupe ;
  - les plages d'adresses sont dites, jamais choisies ;
  - un hôte de la liste que le plafond ne tient plus (relu à chaud chez l'entreprise) reste coché, « Hors du plafond actuel de son connecteur : le connecteur le refusera. », à décocher ; un hôte d'un connecteur retiré est sous « Plus dans la liste ».
- **Vide par défaut** : « Ce projet n'atteint aucun hôte d'un réseau privé. », sinon « 2 hôtes atteints ». Chaque case s'enregistre au geste (`private_network_set_project`), le cœur refusant un hôte hors du plafond (sa phrase en notification). Sans connecteur appairé : la page le dit, avec « Ouvrir Réseau privé de l'espace ».
- **La liste proposée par le `.escouade.yml`** (clé `private_network.hosts`, voir *.escouade.yml*) : tant qu'elle n'est pas acceptée, un encadré « Proposée par .escouade.yml » (« Proposée par l'équipe Plateforme » quand elle vient des `defaults` du `.escouade.yml` d'équipe) dit chaque hôte avec le connecteur dont le plafond le tient (« par Acme ») ou « dans aucun plafond : laissé de côté », et « Accepter cette liste ». Rien n'est atteint avant : le dépôt ne choisit jamais. Accepter (`private_network_accept`, avec l'empreinte lue) fait de la proposition la liste du projet (les hôtes qu'aucun plafond ne tient laissés de côté), et garde son empreinte : la page dit ensuite « La liste proposée par .escouade.yml est acceptée (empreinte 3f9c1a2b). Tu peux encore la changer ici. ». Une proposition qui a changé depuis sa lecture est refusée (« La liste proposée a changé depuis : relis-la. ») ; le fichier qui change redemande l'accord, la liste gardée restant celle d'avant.
- **Imposée par l'équipe** (`private_network.hosts` dans `enforced` du `.escouade.yml` d'équipe) : un encadré « Imposée par l'équipe Plateforme » liste ses hôtes, avec « dans aucun plafond : pas encore atteint » pour ceux qu'aucun plafond ne tient ; les cases sont grisées, les champs absents ; le cœur refuse de la changer et d'accepter une proposition (« La liste du réseau privé de ce projet est imposée par l'équipe … »).

### La liste proposée, côté cœur

- **L'empreinte** : SHA-256 de `private-network/1` suivi des hôtes mis en forme (`hôte:port`), triés et sans doublon : le même ensemble d'hôtes, quel que soit leur ordre ou leur casse, donne la même. Gardée avec la liste du projet dans `private-network.json` (`"accepted"`) ; une liste vidée qui a une proposition acceptée y reste (vide), pour que la proposition ne revienne pas.
- **La proposition** vient du `.escouade.yml` du dépôt ; si le dépôt n'en dit rien, des `defaults` du `.escouade.yml` d'équipe. **Chaque hôte va au connecteur dont le plafond le tient**, le premier par son nom s'il y en a plusieurs ; aucun : laissé de côté.
- **Imposée** (`enforced` de l'équipe) : écrite par le cœur à chaque lecture du `.escouade.yml` du projet et à chaque ouverture de sa page, quand elle diffère de la liste gardée (un connecteur appairé après coup y fait entrer ses hôtes) ; jamais par l'utilisateur ni un agent.
- Une stratégie du poste géré ne fixe pas la liste d'un projet (les stratégies ne visent pas un projet) : `servers.privateNetwork` à `false` coupe tout le réseau privé.

### La boîte « À toi »

- **Un connecteur coupé depuis plus de 10 minutes dont la liste d'un projet a besoin** est une ligne de la boîte, une vue d'Escouade (voir *La boîte « À toi »*) : « Réseau privé coupé », « Le réseau privé de Acme est coupé depuis 14:32 », sur le premier des projets qui en ont besoin, dans « Aujourd'hui ». **Une seule par connecteur**, quel que soit le nombre de projets ; sa note dit combien en ont besoin, et que les agents n'atteignent rien de ce réseau tant que le connecteur ne revient pas, chez l'entreprise. Son geste, « Voir le réseau privé », ouvre Réglages de l'espace › Réseau privé ; elle se reporte (« Plus tard ») comme une autre vue.
- **Elle part à son retour** : lue de l'état des connecteurs à chaque lecture de la boîte, elle n'est plus là dès que son canal est rouvert. Une nouvelle coupure fait une nouvelle ligne (son « Plus tard » ne passe pas de l'une à l'autre).
- Le cœur du serveur regarde toutes les 15 s si un connecteur passe ses 10 minutes ou revient, et dit alors à la fenêtre de relire la boîte. Comme les autres vues, rien de tout cela tant que le serveur MCP est éteint.

### Les essais

- **Rust** : `privatelist_tests` (la clé du fichier mise en forme et ce qui n'est pas un hôte dit, l'empreinte indépendante de l'ordre, la proposition accordée par son empreinte puis redemandée quand elle change, la liste imposée par l'équipe écrite et non changée, les `defaults` de l'équipe en proposition, aucun outil MCP qui nomme le réseau privé, la vue « À toi » à 10 minutes puis partie au retour, une par connecteur, contre un faux connecteur de la crate du protocole) ; ceux de `projectfile` et de RP-4.
- **Vitest** : `src/lib/private-network.test.ts` (les hôtes et les plafonds comme la porte les juge, l'état et la version d'un connecteur, le compte à rebours et la commande, le journal filtré, l'état de la proposition) et `src/components/settings/NetworkPage.test.ts` (les deux pages et la ligne de la boîte).
- **e2e** : `tests/e2e/private-network.spec.ts`, contre un `escouade-server` de l'essai (son entrée en TLS sur 127.0.0.1, une autorité faite par openssl) et le vrai `escouade-connector` construit à côté de l'app, un plafond de noms de l'essai jamais joints : le code, la commande lancée, le connecteur connecté avec sa version et son plafond, la proposition acceptée et une case cochée écrites dans `private-network.json`, puis le connecteur retiré. Aucun réseau réel.

## Les trois cas, essayés de bout en bout (RP-8, ESC-605)

Les trois cas du besoin (*Ce que c'est*) essayés ensemble, de l'agent à l'hôte de l'entreprise et retour, contre un **faux réseau privé local** : rien d'un réseau réel, ni VPN ni réseau d'entreprise ; chaque clé, certificat et code est fait au début de l'essai et part avec lui.

### Le faux réseau privé d'Acme

`tests/private-network/network.mjs` le monte et le démonte (`node tests/private-network/network.mjs up <dossier> [--ports ssh,npm,api]`, puis `down <dossier>`, qui arrête son process et retire son dossier ; `serve` le tient au premier plan). Tout écoute sur 127.0.0.1, sous des noms en `*.acme.internal` que seul le connecteur de l'essai résout :

| Nom | Ce qu'il sert | Pour |
| --- | --- | --- |
| `gitlab.acme.internal` | Un hôte git en SSH (`tests/private-network/sshd.mjs`, écrit avec `node:crypto` seul : curve25519, ed25519, aes128-ctr, hmac-sha2-256 ; l'utilisateur `git` et une clé faite par `ssh-keygen` à l'essai ; `git-upload-pack` et `git-receive-pack` d'un dépôt sous sa racine, rien d'autre) et le dépôt `acme/app.git` | C1 |
| `npm.acme.internal` | Un registre npm en HTTPS, le paquet `@acme/hello` | C2 |
| `api.acme.internal` | Une API en HTTPS, `GET /health` | C3 |
| `wiki.acme.internal` | Rien : dans le plafond, jamais dans la liste du projet | un refus de la porte |
| `metadata.acme.internal` | Rien : résolu en `169.254.169.254`, les métadonnées d'un cloud | un refus du connecteur |

Les deux certificats sont signés par une autorité de l'essai (openssl), qui signe aussi celui de 127.0.0.1 pour l'entrée des connecteurs du serveur. Le dépôt tient ce qu'un agent lance : son `.npmrc` vers le registre, `npm test` (`test.mjs`) qui appelle l'API par le `fetch` de Node.

### Le connecteur de l'essai

`crates/escouade-connector/examples/e2e-connector.rs` : le service même d'`escouade-connector` (`commands::pair`, `run::run`), avec deux choses qu'un vrai n'a jamais : un **résolveur de l'essai** (`--hosts`, un fichier JSON nom → adresse ; un autre nom n'est pas trouvé, aucun DNS n'est interrogé) et **la boucle locale permise** (`Guards::loopback_for_tests`), les hôtes du faux réseau écoutant sur 127.0.0.1 ; tous les autres contrôles restent (les métadonnées, le lien local, les plages du plafond). Et `--version X.Y.Z`, la version qu'il dit au serveur, pour le connecteur trop ancien. C'est un exemple de la crate, jamais un de ses programmes : la release ne construit que `escouade-connector`, qui n'a rien de tout cela.

### Ce qui est essayé

Un `escouade-server` de l'essai, sa porte et son entrée en TLS, un appareil appairé qui lui parle par l'API distante comme la fenêtre ; le connecteur appairé par le code de « Ajouter un connecteur », son plafond dans un `connector.toml` de l'essai ; un projet dont la liste tient les hôtes des trois cas et celui des métadonnées. Un agent du faux `claude` (le scénario `[exécute] <commande>`, qui lance vraiment la commande avec l'environnement de l'agent, comme l'outil Bash de Claude Code) qui ne sait rien du connecteur :

- **C1** : `git clone git@gitlab.acme.internal:acme/app.git` puis `git push` d'une branche, par le `ProxyCommand` de `ssh` (`escouade-server via`) ; le `ssh` de l'utilisateur du serveur (`GIT_SSH_COMMAND=ssh -F <config>`, sa clé, l'hôte connu) gardé sous celui de la porte ;
- **C2** : `npm install` depuis le registre de l'entreprise, par `HTTPS_PROXY` ;
- **C3** : `npm test`, dont le test appelle l'API par le `fetch` de Node (`NODE_USE_ENV_PROXY=1`, l'autorité d'Acme dans `NODE_EXTRA_CA_CERTS`, comme un serveur réglé pour son entreprise).

Puis les refus et la vie d'un connecteur, lus **à la porte** (ce que reçoit l'agent : `tests/private-network/probe.mjs` fait un `CONNECT` et dit la réponse), **au journal** des deux bouts (celui de la porte par l'espace, celui du connecteur en JSON) et **dans l'interface** :

- un hôte du plafond hors de la liste du projet : `403`, « … n'est pas dans la liste du projet … », jamais demandé au connecteur ;
- les métadonnées d'un cloud : refusées par le connecteur une fois le nom résolu, la raison au journal des deux bouts ;
- un hôte que l'entreprise retire de son plafond (`connector.toml` relu à chaud) : refusé dès que le serveur a le nouveau plafond ;
- le connecteur coupé : « Coupé depuis » dans Réglages de l'espace › Réseau privé, un flux refusé aussitôt (« le réseau privé d'Acme est injoignable depuis 09:25 »), la demande de la boîte « À toi » (après 3 s dans l'essai : `ESCOUADE_TEST_DOWN_ASK_MS`, lue par une build de développement seulement) ; puis repris sans rien refaire : la demande part, l'hôte git répond de nouveau ;
- un connecteur trop ancien (`2.0.0` face à un serveur 2.3) : refusé, « trop ancien » et ce qu'il faut faire dans l'interface, `version-refused` à son journal, rien ne passe.

Ni code d'appairage ni jeton dans les journaux.

### Où ça tourne

- **`tests/private-network/e2e.mjs`**, sans fenêtre : dans la CI Linux (le job `server-linux`, x64, sur le serveur sans le bureau, Node 24) et en local (`node tests/private-network/e2e.mjs`, après `cargo build --bin escouade-server`, `cargo build -p escouade-connector --example e2e-connector` et `sh scripts/plugins-wasm.sh` ; `ESCOUADE_PORT_BASE` donne les ports d'un worktree).
- **`tests/e2e/private-network-cases.spec.ts`**, dans la fenêtre (Playwright, la CI Windows et en local) : la fenêtre sur l'espace du serveur, le connecteur ajouté et la liste du projet cochée dans les Réglages, l'agent piloté depuis sa conversation, puis le journal et ses raisons, « Coupé depuis », la ligne de la boîte « À toi », « trop ancien ».

### Ce qui attend l'essai réel

Ce que seul l'utilisateur peut essayer, dans un vrai réseau d'entreprise :

- un connecteur **derrière un vrai proxy d'entreprise avec inspection TLS** (Zscaler ou autre), son autorité dans `connector.toml` ; un proxy qui coupe les connexions longues ;
- un **vrai GitLab** (ou autre) en SSH avec une vraie clé de déploiement, sur le port 22, un vrai registre (Nexus, Artifactory) et une vraie API de recette, résolus par le **vrai DNS** de l'entreprise (l'essai n'en a aucun) ;
- **le connecteur installé en service** sur une vraie machine de l'entreprise (systemd, le service Windows, l'image), à travers sa vraie sortie ;
- **la fiche pour le service informatique lue par un vrai service informatique**, et sa règle de pare-feu ou de proxy écrite par lui ;
- les clients que l'essai ne couvre pas : Java (Maven, Gradle) hors de l'image, Python, Go, un harness réel (Claude Code, Codex) qui lance ces commandes.

## Limites

- TCP seulement : ni UDP, ni ICMP ; rien du réseau de l'entreprise vers le serveur.
- La porte est une consigne, pas une cloison : les agents d'un serveur partagent un compte, et un agent détourné peut ignorer les variables, lire celles d'un autre agent et se présenter pour un autre projet ; ce qui tient, c'est le plafond du connecteur. L'interface le dit. Les noms en boucle locale n'ont même pas de jeton : tout process du conteneur joint chaque hôte des listes, comme le premier projet qui le liste.
- Le connecteur borne l'entrée dans le réseau de l'entreprise, pas la sortie du serveur vers Internet (R11).
- Le proxy de l'entreprise, pour la sortie du connecteur et sa mise à jour : Basic seulement (ni NTLM, ni Kerberos), et en `http://`.
- Ce qui ne suit pas les variables de proxy (Java : Maven, Gradle ; le `fetch` de Node sans `NODE_USE_ENV_PROXY` ; un programme qui ouvre ses sockets lui-même) ne passe par la porte que dans l'image, par les noms en boucle locale (RP-7) ; hors de l'image, il lui faut sa propre configuration de proxy (*La préparation d'un projet Java*). Un nouvel hôte d'une liste veut sa ligne `extra_hosts` et un redémarrage du conteneur.
- Le journal de la porte n'est gardé qu'en mémoire : il repart de zéro au redémarrage du serveur ; Réglages de l'espace › Réseau privé › Journal le montre (RP-5).
- Un attaquant réparti sur beaucoup de sources peut fermer l'appairage à tous, minute après minute (jamais les canaux des connecteurs appairés) : on réessaie la minute suivante, ou on filtre l'entrée par adresse.
- Sous Windows, la clé scellée pour la machine s'ouvre par tout compte de la machine : seuls les droits de son dossier la gardent ; et LocalService peut écrire le dossier de son programme (pour sa mise à jour automatique) : un connecteur détourné pourrait s'y installer à demeure. Sous Linux, le service n'écrit jamais son programme.
- macOS : ni service ni signature d'Apple ; pas de `.msi` sous Windows pour l'instant.
- L'essai du service Windows ne tourne que dans la CI (il faut un administrateur).

## Les tickets

- **RP-1** (ESC-597) : la porte dans `escouade-server`, les variables des agents, `escouade-server via`. **Fait.**
- **RP-2** (ESC-598) : la crate `escouade-connector-proto`. **Fait.**
- **RP-3** (ESC-599) : le programme `escouade-connector`, et l'appairage dans la crate du protocole. **Fait.**
- **RP-4** (ESC-600) : l'entrée des connecteurs, l'appairage côté serveur, la stratégie `servers.privateNetwork`. **Fait.**
- **RP-5** (ESC-601) : Réglages de l'espace et du projet › Réseau privé, le `.escouade.yml`, la boîte « À toi ». **Fait.**
- **RP-6** (ESC-602) : la distribution et la mise à jour du connecteur. **Fait.**
- **RP-7** (ESC-603) : les noms en boucle locale dans l'image (`--gate-loopback`, `gate-hosts`, les Compose). **Fait.**
- **RP-9** (ESC-604) : les guides du site, la fiche pour le service informatique, la recette Java.
- **RP-8** (ESC-605) : les trois cas de bout en bout, contre un faux réseau privé local. **Fait.**

Ce qui attend l'utilisateur ensuite : un essai réel dans un vrai réseau d'entreprise (un connecteur derrière un vrai proxy avec inspection TLS, vers un vrai GitLab), la fiche lue par un vrai service informatique, et une première vraie release qui publie le connecteur (ses fichiers signés, l'`.exe` signé par Artifact Signing, l'image).

## Les guides du site (RP-9, ESC-604, fait)

Dans `website/`, en français et en anglais, le groupe « Réseau privé » de la documentation (`app/data/docs.ts`, après « Serveur d'équipe »), cinq pages sous `content/docs/{fr,en}/private-network/` :

| Page | Ce qu'elle dit |
| --- | --- |
| `introduction`, « Atteindre un réseau privé » | Le besoin (les trois cas : git en SSH, registre, API des tests), les quatre voies et ce que chacune demande et laisse joindre, comment choisir (V0 quand l'entreprise héberge la machine, le connecteur sinon, V1 si elle ne donne qu'un compte VPN), ce que V1 et V3 ne font pas (V1 non construite, une recette ; V3 non construite), « Où vont mes données ? », la sécurité en une phrase |
| `company-server`, « Escouade dans le réseau de ton entreprise » (V0) | Qui fait quoi, l'installation par le proxy de l'entreprise, l'adresse https à travers le VPN (le certificat de l'entreprise, ou le certificat propre du serveur), Réglages › Avancé › Réseau de l'espace du serveur (proxy, exclusions, « Ne jamais sortir sans le proxy », autorités), les trois cas, ce qu'un agent peut joindre |
| `connector`, « Le connecteur » (V2) | Comment ça marche, ouvrir l'entrée (`--connector-listen`, `--connector-cert`/`--connector-key`, `--connector-url`, le 443 par un domaine), ajouter un connecteur (« Ajouter un connecteur », `escouade-server connector pair`), installer (Linux par `install-connector.sh`, Windows par `escouade-connector install`, l'image et son Compose), écrire `connector.toml` et son plafond, ce que le connecteur refuse toujours, `pair` et `check`, la liste d'un projet (Réglages du projet › Réseau privé, `private_network.hosts` du `.escouade.yml`), les refus que voit l'agent, Java (`--gate-loopback`, `gate-hosts`), le journal, la mise à jour (`update`, `auto_update`), retirer, les limites du § 4.10 |
| `it-sheet`, « La fiche pour le service informatique » | Les sept points du § 4.9 pour un RSSI : ce qu'il ouvre, ce qu'il laisse entrer, ce qu'il journalise, ce qu'il garde, comment l'arrêter, ce qu'il ne fait pas, ce qui reste à la charge de l'entreprise ; puis les fichiers et leurs signatures |
| `vpn-client`, « Le serveur client du VPN » (V1) | La recette, non construite dans Escouade : un client VPN en espace utilisateur qui expose un SOCKS sur 127.0.0.1 (`wireproxy` pour WireGuard, `openconnect` et `ocproxy` pour AnyConnect ou GlobalProtect), Privoxy devant lui qui envoie les noms de l'entreprise au SOCKS et le reste directement, Privoxy en proxy de l'espace derrière la porte (`--gate`, pour que `ssh` passe par `escouade-server via`) ; ses réserves : un compte VPN pour une machine, l'authentification forte qui casse le H24, tout ce que le compte joint, un agent le joint (les listes des projets ne valent que pour les connecteurs). Décision proposée `reseau-prive-rp-9-la-recette-v1-passe-pa` |

- **La FAQ « Où vont mes données ? »** de la page d'accueil (`app/data/fr.ts`, `en.ts`) et la section du même nom de « Atteindre un réseau privé » disent qu'Escouade, l'éditeur, ne voit rien du réseau privé (aucun relais, aucune télémétrie du connecteur) ; le serveur voit les noms, ports, octets et durées, jamais le contenu chiffré de bout en bout.
- **Les liens** : une section « Atteindre un réseau privé » dans « Le serveur d'exécution » (et ses commandes et options : `connector pair`, `connectors`, `via`, `--gate`, `--connector-*`), « Sur un serveur, avec la porte du réseau privé » dans « Réglages : le réseau », « Un serveur qui joint le réseau de ton entreprise » dans « Ajouter un serveur ».
- **Ce que les guides citent** vient du code de RP-3 et RP-4, et des branches de RP-5 (l'interface, ESC-601), RP-6 (la distribution, ESC-602) et RP-7 (les noms en boucle locale, ESC-603), relues avant d'écrire. Les pages portent l'avertissement « aperçu de la 2.3 », comme le mode serveur.
- **Les essais** : le build et les tests de `website/` en local (`npm run generate`, `npx vitest run`) : les pages dans les deux langues, leurs liens et leurs ancres, leurs sections, la typographie.
