# Escouade à distance : le mode serveur et le téléphone (chantier)

> **Vocabulaire (ESC-857, 2026-12-11).** La machine que ce document appelle « serveur », où tourne `escouade-server`, est un **serveur d'exécution** dans l'interface, à côté des **serveurs d'équipe** ([`TEAM-SERVER.md`](TEAM-SERVER.md)). « Se connecter à un serveur » s'appelle maintenant « Ajouter un serveur ». Depuis EX-6 (2026-12-13), il se joint en https seulement : les passages sur le tunnel SSH et `~/.ssh/config` décrivent l'avant.

Deux demandes, une même fondation :

- **Le téléphone** : suivre et piloter Escouade depuis son téléphone, hors de chez soi. Voir les agents qui attendent, répondre à une autorisation ou une question, envoyer un message, regarder le Kanban, ouvrir le serveur de dev d'un agent pour le tester.
- **Le mode serveur** (demandé par un utilisateur, relayé le 2026-10-25) : « lancer Escouade sur un serveur VPS et utiliser le client ici pour piloter à distance (et laisser tourner H24) ».

Dans les deux cas, le cœur (agents, Git, Kanban, terminaux, serveur MCP) tourne sur une machine, et l'interface sur une autre. Ce document décrit d'abord la fondation commune, puis le mode serveur, puis le téléphone.

Le remote control (claude.ai et l'app Claude) existe déjà pour la conversation d'un agent. Ce chantier couvre le reste d'Escouade.

## En bref

C'est faisable, et c'est la même fondation que le téléphone. Rien n'est prêt aujourd'hui. Le cœur et l'interface se parlent par l'IPC de Tauri, dans un seul process. Le cœur suppose aussi qu'il tourne sur le poste de l'utilisateur, celui qui a le micro, les notifications, l'Explorateur, les sélecteurs de dossier, le trousseau et le navigateur des connexions.

**Ce qui marche dès aujourd'hui, sans rien développer** (non essayé par nous) :
- Installer Escouade pour Linux (AppImage ou deb) sur un VPS qui a un bureau, et s'y connecter par un bureau à distance (xrdp, VNC).
- Fermer la fenêtre la réduit dans le tray, et les agents continuent.
- Le remote control de claude.ai suit une conversation depuis le téléphone.
- Limites :
  - le bureau à distance est à installer ;
  - sous Linux, il n'y a pas de trousseau, donc les clés d'API de Cursor et des voix en ligne ne s'enregistrent pas ;
  - il n'y a pas de notification système sous Linux ;
  - la voix utilise le micro du serveur.

## L'état du code (main, 2026-10-25)

- **Front → cœur.**
  - Un seul module, `src/lib/ipc.ts` : l'objet `api` et ses quelque 200 appels `invoke`.
  - Aucun `listen` : tous les événements passent par un `Channel<UiEvent>` ouvert une fois par `api.subscribe`, avec 29 sortes d'événements.
  - Changer de transport, côté front, touche ce module seul.
- **Cœur.**
  - 199 commandes Tauri (`commands.rs`), qui prennent `State<Arc<Core>>` et des `Channel`.
  - `hub.rs` ne garde qu'un abonné : le dernier qui s'abonne reçoit tout.
- **Terminaux.**
  - Un `Channel<ArrayBuffer>` par terminal.
  - Seules les interfaces des agents (vues TUI) gardent leur sortie (4 Mo) pour la rejouer à l'ouverture. Un terminal simple ou un lancement n'a pas de tampon.
- **Lien du cœur à Tauri.**
  - `Core<R: Runtime>` tient un `AppHandle`, pour peu de choses : la version, les notifications, le clignotement et l'affichage de la fenêtre, le tray, la mise à jour et le redémarrage.
  - Les tests font déjà tourner le cœur entier sans WebView (`tauri::test::mock_app`, `core_tests.rs`), mais en test seulement.
- **Réseau.** Tout écoute sur 127.0.0.1 :
  - le serveur MCP (ports 47000 à 47999, jeton Bearer, contrôle de `Host`, refus de toute `Origin`) ;
  - le serveur des hooks ;
  - `opencode serve`.

  Rien n'est exposé.
- **Cycle de vie.**
  - Fermer la fenêtre garde les agents.
  - Quitter les arrête : le tour en cours est perdu, et chacun reprend sa session au lancement suivant.
- **Trousseau.**
  - Windows et macOS seulement.
  - Sous Linux, les secrets des intégrations et le jeton MCP vont dans un fichier lisible du seul propriétaire.
  - Les clés d'API de Cursor et des voix en ligne ne s'enregistrent pas du tout.

## La fondation commune

1. **Le cœur sans Tauri.**
   - Un trait `Host` (version, notifier, attirer l'attention, tray, se mettre à jour, redémarrer) remplace l'`AppHandle`.
   - L'app de bureau l'implémente avec Tauri ; le serveur l'implémente sans.
   - Le cœur devient une bibliothèque qui tourne dans un process sans fenêtre.
2. **Une API distante du cœur.**
   - Les mêmes commandes que l'IPC, servies en WebSocket :
     - requêtes et réponses en JSON ;
     - événements poussés ;
     - flux binaires des terminaux multiplexés sur la même connexion.
   - Une seule liste des commandes, par une macro qui enregistre chacune pour Tauri et pour l'API, pour que les deux ne divergent jamais.
   - Ce n'est pas l'API des plugins (`PLUGINS.md`), qui est publique, stable et réduite. L'API distante a son propre numéro de protocole, distinct de la version de l'app (ESC-834, « Le protocole et ses versions » ci-dessous). À la connexion, le client et le serveur se disent leur protocole et ne refusent qu'un protocole hors de leur plage, avec le côté à mettre à jour (« Mettre à jour le serveur »).
3. **Plusieurs clients à la fois.**
   - `hub.rs` accepte plusieurs abonnés.
   - L'état de l'interface (`UiState` : projet actif, vue, agent choisi, disposition) est gardé par client.
   - Une réponse donnée par un client (autorisation, question) se ferme chez les autres, comme une réponse venue de claude.ai.
   - L'accord au harness d'un plugin tiers (audit SEC-01, ESC-589) se demande **au client qui lance** : son démarrage refusé le dit, le client lit la ligne entière (`harness_launch_ask`) et l'accepte ou la refuse (`harness_agree`, avec l'empreinte lue) ; `harness_launches` dit les harness qui attendent. Ce sont des commandes de la liste unique : rien de propre au transport.
4. **Reprendre après une coupure.**
   - À la reconnexion, le client reçoit l'état entier (`InitialState`), puis les événements.
   - Chaque terminal et chaque lancement garde un tampon de sortie, comme les interfaces d'agent, pour retrouver l'écran.
5. **Le front sur deux transports.** `ipc.ts` choisit l'IPC de Tauri (en local) ou la WebSocket (à distance), sans toucher aux composants.
6. **Jamais un port ouvert sur Internet.**
   - L'API écoute sur 127.0.0.1 (ou dans le tunnel WireGuard), et on l'atteint par un tunnel.
   - Un jeton d'appareil s'ajoute, révocable un par un, en défense en profondeur si le tunnel fuit.
   - Le raisonnement est celui du téléphone, plus bas : un serveur qui lance des agents, des terminaux et des commandes ne s'expose pas en HTTP.

### L'inventaire des usages de Tauri (ESC-451, 2026-11-14)

Relevé sur `release/2.3` : chaque usage de Tauri dans le crate de l'app (`src-tauri/src`), et ce qu'il devient. Trois classes :
- **Bureau** : il reste dans l'app de bureau, et le client distant le garde chez lui ; le cœur n'en a pas besoin.
- **Événement** : le cœur ne le fait plus lui-même en mode serveur ; il le publie, et le client le rend.
- **Change de machine** : la table « Ce qui change de machine », plus bas, dit ce qu'il devient.

**Dans le cœur (`Core`), par l'`AppHandle`.** Il passe désormais par le trait `Host` (`host.rs`), dans l'ordre de ses méthodes :

| Usage | Où, avant | Méthode de `Host` | Classe |
| --- | --- | --- | --- |
| La version de l'app (`package_info`) | `Core::load` (télémétrie), `commands::initial_state` | `version` | Reste au cœur : le serveur a la sienne, que le client affiche ; ils vont ensemble par leur protocole (ESC-834) |
| Le dossier des ressources (graine des plugins, ESC-338) | `Core::load` | `resource_dir` | Reste au cœur : à côté du binaire du serveur |
| L'origine des fichiers déposés (`FileOrigins`, Windows) | `Core::load`, par `try_state` | `file_origins` | Change de machine : les fichiers joints sont toujours une copie envoyée |
| L'utilisateur regarde la fenêtre (visible, au premier plan) | `Core::alert` (`notify::window_attended`) | `attended` | Événement : le client dit s'il est regardé |
| La fenêtre à l'écran | `updates::snapshot` (redémarrage automatique) | `window_visible` | Événement, de même |
| Le carillon | `Core::alert` (`notify::play_chime`) | `chime` | Événement |
| Le clignotement de la barre des tâches, le rebond du Dock | `Core::alert` (`notify::flash`) | `flash` | Événement |
| La notification système (toast WinRT, `tauri-plugin-notification` sous macOS) ; un clic montre la fenêtre et l'agent | `Core::alert` (`notify::toast`, `notify::show_main`) | `notify` | Événement |
| Le compte des agents qui attendent, dans le tray (icône, info-bulle) | `Core::update_tray` (`tray_by_id`) | `show_waiting` | Événement |
| Les menus natifs dans la langue de l'interface | `Core::relabel_menus` (`menus::relabel`) | `relabel` | Bureau |
| Ouvrir un lien, un fichier, montrer un fichier dans son dossier (opener) | `sentfiles` (fichiers envoyés par un agent, images locales), commandes `open_url`, `open_path` | `open` | Change de machine (fichiers des agents téléchargés, « Afficher » dans le panneau Fichiers) |
| L'image du presse-papiers (GTK, sous Linux) | commande `clipboard_image` | `clipboard_image` | Change de machine : lue par le client, envoyée |
| Lâcher le micro en quittant (`Voice`, état de Tauri) | `Core::shutdown` (`try_state`) | `release_devices` | Change de machine : la voix tourne sur le poste |

**Dans le cœur, sans l'`AppHandle`.**
- `tauri::async_runtime` (`spawn`, `spawn_blocking`, `block_on`), partout : c'est Tokio, sans fenêtre ; il marche tel quel dans un process sans fenêtre. Il deviendra `tokio` quand le cœur sortira du crate de l'app.
- `tauri::ipc::Channel` dans `hub.rs` : le hub prend désormais n'importe quelle fonction pour abonné (`Hub::subscribe`) ; le `Channel` de la WebView n'en est qu'un (`Hub::set_channel`). Événement : c'est le chemin de l'API distante (fondation 2).
- `tauri_plugin_opener` en fonctions libres (`outside.rs`, `fsedit::reveal`) : appelées par `TauriHost::open`, et par la commande « Afficher dans l'Explorateur » (Bureau, puis panneau Fichiers à distance).
- `tauri::webview_version` dans la télémétrie : Bureau (un serveur n'a pas de WebView).
- Les chemins des données (`paths`, dans `escouade-model`) ne doivent rien à Tauri : `~/.escouade` ou `ESCOUADE_DATA_DIR`, sur toutes les machines.

**Autour du cœur : l'app de bureau** (`lib.rs`, `commands.rs` et les modules de la fenêtre). Rien n'en passe dans le cœur :

| Usage | Où | Classe |
| --- | --- | --- |
| Les 347 commandes (`#[tauri::command]`, `State<Arc<Core>>`), leurs `Channel` (événements, terminaux) | `commands.rs`, `windowthread.rs` (leurs voies, hors du fil de la fenêtre) | Restent, et servent aussi l'API distante par une seule liste (fondation 2) |
| `single-instance` (D-Bus sous Linux) | `lib.rs` | Bureau ; hors bureau, un verrou par fichier (`headless::InstanceLock`, ci-dessous) |
| `window-state`, la fenêtre et sa navigation, le zoom, le thème | `lib.rs`, `navigation.rs` | Bureau |
| Le tray et ses menus, le menu de l'app sous macOS | `lib.rs`, `menus.rs` | Bureau ; le compte de ce qui attend lui arrive par événement |
| Les notifications de mise à jour (`toast_with_button`), `show_main` | `notify.rs`, `updates.rs`, `deeplink.rs` | Bureau |
| Les liens `escouade://` (`deep-link`) | `deeplink.rs` | Bureau (le client les reçoit) |
| Les dialogues (`dialog` : enregistrer une image, recharger avec des fichiers non enregistrés ; le sélecteur de dossier est appelé par le front) | `commands.rs`, `navigation.rs` | Change de machine (navigateur des dossiers du serveur) ou reste au client |
| L'updater et le redémarrage (`updater`, `process`) | `updates.rs` | Change de machine : le client et le serveur, chacun le sien |
| Les pages des lancements (WebViews à part, ESC-311), la fin du process de la page | `devpage.rs`, `pagecrash.rs` | Change de machine (port relayé vers le serveur de test) ; Bureau pour la page |
| L'origine des fichiers déposés | `fileorigin.rs` | Change de machine |
| Les serveurs de langage de l'éditeur (ESC-446) : leur gestionnaire tenu par l'app (`lsp::for_app`, état de Tauri), leurs messages à la fenêtre par `emit` (`TauriSink`) | `lsp/mod.rs`, `lib.rs` | Change de machine : ils tournent sur le serveur, à côté des dépôts ; leurs messages deviennent des événements pour le client (fondation 2) |
| Le raccourci global de l'Overseer (ESC-468, `tauri-plugin-global-shortcut`) : le cœur tient le raccourci choisi (`hotkey::Hotkey`) et l'inscrit par un `Arc<dyn Keys>` que l'app lui donne (`PluginKeys`, sur l'`AppHandle`) ; une touche pressée ouvre l'écran de l'Overseer par son lien (`escouade://overseer`, `deeplink`) | `hotkey.rs`, `lib.rs`, `overseer_core.rs` | Bureau : le raccourci est celui du poste ; sans fenêtre, aucune touche n'est inscrite ; à distance, le client l'inscrit chez lui et ouvre l'écran de l'espace |

### La fondation 1 (ESC-451, 2026-11-14) : le cœur sans `AppHandle`

- **`Core` n'est plus générique** sur le runtime de Tauri (`Core<R: Runtime>` disparaît, avec `ToolCtx`, `Tools`, `McpServer` du serveur MCP) : il tient un `Arc<dyn Host>` à la place de l'`AppHandle`. `Core::load` prend un `AppHandle` (l'app, et les tests sur `tauri::test::mock_app`) ou un hôte à lui (`IntoHost`).
- **Deux hôtes** (`host.rs`) :
  - `TauriHost`, celui du bureau : il fait tout comme avant, par les mêmes fonctions (`notify`, `menus`, `outside`, `clipboard`). Rien de visible ne change.
  - `HeadlessHost`, sans fenêtre : il publie ce que le bureau montrerait (`HostEvent` : carillon, clignotement, notification, compte de ce qui attend, ce qu'il faudrait ouvrir) à chacun de ses abonnés ; personne ne regarde de fenêtre, il n'a ni presse-papiers ni micro.
- **Le hub** prend une fonction pour abonné : un process sans fenêtre reçoit les `UiEvent` sans WebView. Il garde un seul abonné ; plusieurs viendront avec la fondation 2.
- **Le verrou du dossier de données** (`headless::InstanceLock`) : un fichier `instance.lock` verrouillé par le système (`flock` sous Unix, ouvert sans partage sous Windows), lâché avec le process quelle que soit sa fin. Le process sans fenêtre le prend avant de charger le cœur, et refuse un dossier déjà tenu ; l'app de bureau le prend aussi, sans s'arrêter si elle ne l'a pas (`single-instance` l'en garde déjà), pour qu'un process sans fenêtre ne démarre pas sur ses données.
- **Le cœur sans fenêtre** (`headless::Headless::start`) : le verrou, l'hôte sans fenêtre, `Core::load`, puis `Core::start` comme l'app (Kanban, Git, enregistrements). C'est ce que lancera `escouade-server`.
- **L'essai court, en test** (`headless_tests.rs`, dans `cargo nextest` sur les trois systèmes, la CI Linux comprise) : sous Linux, sans `DISPLAY` ni `WAYLAND_DISPLAY`, le cœur sans fenêtre crée un projet, lance un agent sur le faux `claude` et le mène à la fin de son tour ; le hub dit l'agent fini, et l'hôte publie le carillon, le clignotement et la notification de fin. Essayé aussi sous WSL, WSLg écarté.
- **Ce qui restait lié à Tauri** : le crate de l'app liait toujours WebKitGTK et GTK, même sans fenêtre. Fait par ESC-514 sans sortir le cœur dans un crate à lui : une feature `desktop` du crate de l'app, et `escouade-tauri-shim` à la place de Tauri sans elle (`docs/CRATES.md`, § 14 ; « Le mode serveur, MS-1 » ci-dessous).

### La fondation 2a (ESC-478, 2026-11-16) : l'API distante du cœur

La spec la décrit (« Escouade à distance › L'API distante »). Rien ne change pour l'app de bureau tant que l'API est éteinte, ce qu'elle est par défaut.

- **Une seule liste des commandes** (`src-tauri/src/remoteapi/list.rs`) :
  - le crate de macro `crates/escouade-command` fournit `#[command]`, qui donne chaque fonction telle quelle à `#[tauri::command]` et écrit à côté `__remote_<nom>`, son appel par l'API distante (ses arguments lus par les mêmes noms que l'IPC, ses états et ses canaux tirés de l'appel, son résultat rendu comme l'IPC le rend) ;
  - dans `commands.rs`, un module `tauri` fait que `#[tauri::command]` désigne cette macro : aucune ligne de commande n'a changé, et une commande s'y écrit comme avant ;
  - `escouade_command::commands!` prend la liste classée et en fait le `generate_handler!` de l'IPC et la table de l'API : les deux ne peuvent pas diverger ; un test vérifie en plus que chaque `#[tauri::command]` du crate est dans la liste, et que le classement ci-dessous dit la même chose ;
  - `State` de Tauri ne se construit que dans Tauri : les commandes prennent celui de `remoteapi` (même `Deref`, même `inner()`), lu dans les états de Tauri pour l'IPC, dans les `Services` de l'appel pour l'API ; `Maybe` pour un état que le process peut ne pas avoir (la voix et l'updater, absents sans fenêtre : `subscribe` et `save_settings` s'en passent).
- **La WebSocket** (`remoteapi::server`, `remoteapi::proto`) :
  - `ws://127.0.0.1:<port>/remote`, sur 127.0.0.1 seulement, éteinte par défaut : l'app de bureau l'allume quand `ESCOUADE_REMOTE_API` donne un port, le cœur sans fenêtre par `Headless::serve_remote` ;
  - avant l'ouverture : le chemin, un `Host` du bouclage (tout port, celui d'un tunnel compris) et pas d'`Origin` sauf celle de la fenêtre d'Escouade (`tauri://localhost`, `http://tauri.localhost`) : une page web du poste est refusée en 403 ; un `Host` ou une `Origin` donnés deux fois, ou une URI absolue d’une autre autorité que le `Host`, en 400 (ESC-688) ;
  - la poignée de main : le premier message, dans les 10 s, donne la version du client et son jeton d'appareil ; le serveur refuse un jeton absent, inconnu ou révoqué (`token`), puis un client qui ne va pas avec lui (`version`, avec la sienne et le côté à mettre à jour : par leur protocole depuis ESC-834, par la même version pour un client d'avant) ;
  - puis des appels `{"t":"call","id","cmd","args"}` et leurs réponses `{"t":"reply","id","ok"|"error","code"?}`, les messages des canaux (`__CHANNEL__:<id>`, comme l'IPC) en JSON ou en binaire (un octet de sorte, l'id sur 8 octets, les octets : la sortie d'un terminal), et ce que publie l'hôte sans fenêtre (`{"t":"host","event"}`) ; un message de plus de 16 Mo ferme la connexion ;
  - chaque appel passe sur la voie de sa commande (`windowthread::lane_of`, comme l'IPC : les frappes d'un terminal gardent leur ordre).
- **Les jetons d'appareil** (`remoteapi::devices`) : la liste dans `remote-devices.json` (nom, dates), chaque jeton au trousseau (`remote-device-<id>`) ou, s'il le refuse (Linux), dans ce fichier lisible du seul propriétaire, comme le jeton MCP ; comparés en temps constant à tous les jetons à chaque connexion ; révoquer un appareil ferme ses connexions. En build de debug seulement, `ESCOUADE_REMOTE_API_TOKEN` donne un appareil « test » gardé en mémoire (les e2e de la fondation 2b).
- **Plusieurs clients** : le hub garde un abonné par client (`remoteapi::Client` : la fenêtre, ou une connexion) ; `subscribe` d'un client ne remplace que le sien. L'état d'interface de la fenêtre reste `core.ui` (enregistré) ; chaque connexion a le sien (`core.client_ui`, oublié à sa fin) ; ce que le cœur y écrit (l'agent créé, le projet ajouté) va au client de l'appel, ce qui disparaît (un agent, un projet) est oublié de tous. Une réponse d'un client se ferme chez les autres : le hub leur pousse le même événement.
- **La stratégie** `servers.remoteApi` (liste unique d'`escouade-policy`) : à `false`, l'API ne démarre pas et refuse chaque nouvelle connexion (`policy`).
- **Pas encore** (2a) : le tampon de sortie des terminaux et la reprise après une coupure, `ipc.ts` sur deux transports et l'app de bureau testée sur l'API, les corps bruts des requêtes : c'est la fondation 2b, ci-dessous ; `escouade-server`, l'appairage, le tunnel, « Se connecter à un serveur ».

### La fondation 2b (ESC-495, 2026-11-16) : la fenêtre sur deux transports, la reprise, les bornes

La spec la décrit (« Escouade à distance › L'API distante »). Rien ne change pour l'utilisateur tant que l'API est éteinte : la fenêtre reste sur l'IPC de Tauri, qui reçoit les mêmes octets qu'avant.

- **`ipc.ts` sur deux transports** (`src/lib/transport.ts`) :
  - `invoke` et `Channel` aux signatures de Tauri ; `ipc.ts` (ses fonctions et leurs signatures inchangées) et les modules qui appelaient le cœur (`opener`, `plugins`, `store`, `teams`, `team-projects`, `team-settings`, `teamboard`) les prennent là ; un test (`transport-only.test.ts`) vérifie qu'aucun autre module n'importe `@tauri-apps/api/core` ;
  - choisi au démarrage : la WebSocket quand la page en a reçu l'adresse (`window.__ESCOUADE_REMOTE__`), l'IPC sinon ; en debug, `ESCOUADE_REMOTE_API` et `ESCOUADE_REMOTE_API_TOKEN` donnés tous deux mettent la fenêtre sur l'API (`remoteapi::window` : la socket liée avant la fenêtre, l'adresse, le jeton et la version donnés par un script d'initialisation de la fenêtre principale, réservé à l'origine de la page d'Escouade ; la CSP ouverte alors au seul `ws://127.0.0.1:*`) ; pas de réglage visible ;
  - sur l'API : mêmes commandes, arguments, résultats et erreurs ; canaux JSON et binaires ; corps bruts et réponses en octets en trames binaires ; les codes de l'API (`desk-only`, `not-served-yet`, `policy`, `token`, `version`, `too-many-connections`, `busy`, `too-large`) rendus en texte de la langue de la fenêtre (zone `remote`) ; les commandes du poste, que le `welcome` nomme, faites par l'IPC de la fenêtre.
- **Ce qui reste propre à la fenêtre** (`@tauri-apps/…` hors de `transport.ts`, la liste que vérifie `transport-only.test.ts` ; depuis BC-2, ESC-711, tout passe par la façade `poste`, dont `poste/window.ts` est le seul module à importer `@tauri-apps/*` : voir « Le client navigateur, BC-2 ») :
  - les dialogues natifs (`@tauri-apps/plugin-dialog` : le sélecteur de dossier de « Nouveau projet », des réglages avancés, du clone d'un projet d'équipe, d'un plugin local, du logo d'un projet) ;
  - le navigateur du système pour un lien de la page d'un plugin ou du store (`@tauri-apps/plugin-opener`) ;
  - la fenêtre et sa WebView (`@tauri-apps/api/window`, `@tauri-apps/api/webview` : la barre de titre, le thème, le zoom) ;
  - les événements des fenêtres des pages de lancement (`@tauri-apps/api/event`, `PagesWindow`) ;
  - côté Rust, ce que l'app de bureau fait de sa fenêtre : ses menus et son tray, le glisser-déposer natif (l'origine des fichiers déposés, `fileorigin` : `attach_origin` et `file_origin` restent refusées à distance, `not-served-yet`) ;
  - par les commandes du poste (`desk-only`, faites par l'IPC de la fenêtre) : les pages des lancements, la voix, le raccourci global, l'updater, les liens `escouade://`, la fin de l'app ;
  - les e2e appellent encore l'IPC de Tauri directement (`window.__TAURI_INTERNALS__`) pour leurs sondes.
- **Le tampon de sortie** (`termlog.rs`) : chaque terminal, lancement, étape d'un lancement de test et connexion de compte garde ses derniers **1 Mo**, numérotés par leur place dans toute la sortie (`TermLog`) ; l'interface d'un agent en TUI garde ses **4 Mo** dans le même anneau (`tui::TuiOutput`, qui rejouait déjà l'écran à l'ouverture d'une vue : pas de second tampon). La fenêtre sur l'IPC reçoit les octets seuls ; un client de l'API les reçoit numérotés (trame `Frame::Term` : la fin de ses octets).
- **La reprise** :
  - le `welcome` donne une **session** (128 bits au hasard), que le client redonne au `hello` suivant ; une session est celle d'un appareil (`remoteapi::sessions`) : celle d'un autre, ou oubliée, n'est pas trouvée, et le client n'y reprend rien ; gardée 15 min après sa dernière connexion, 8 par appareil, 64 en tout, 256 terminaux chacune ;
  - le client rouvre la WebSocket (250 ms, 500 ms, 1 s, 2 s, 4 s, puis toutes les 5 s), redonne sa session, reprend chaque terminal (`{"t":"resume","channels":[{"channel","after"}]}` : la fin des derniers octets reçus) et relit l'état entier (`subscribe`, `state.resync` : les choix de la fenêtre gardés et redonnés au cœur, les terminaux finis entre-temps dits finis par `InitialState.exitedTerminals`) ;
  - le cœur envoie la suite (`Frame::Term`), ou, si le client est trop en retard, tout ce qui reste et le compte de ce qui est perdu (`lost`, que la fenêtre écrit dans le terminal) ; pour une interface d'agent trop en retard, l'écran rejoué (`Frame::Channel`) puis la numérotation (`mark`) ; la fin de la reprise est dite (`resumed`) ;
  - le client ne montre aucun octet deux fois (une fin déjà reçue est sautée) et rien au-delà d'un trou (il redemande la suite) ;
  - un appel resté sans réponse à la coupure est rendu en erreur, jamais rejoué ; un appel fait pendant la coupure échoue aussitôt ; la bande « Connexion au cœur perdue · nouvel essai… » le dit ; un jeton refusé, une autre version ou la stratégie arrêtent les essais, et la bande dit pourquoi.
- **Les bornes** (`remoteapi::server::Limits`, `remoteapi::outbox`) :
  - la file d'envoi d'une connexion : 2048 messages et 8 Mo ; au-delà, les événements de l'état se fondent en une relecture (`resync` : le dernier état gagne), la sortie d'un terminal n'est pas mise en file et le trou est dit (`gap`) quand il y a de la place, pour une reprise par le numéro ; les réponses et les rejeux ne sont jamais jetés, mais au-delà de 96 Mo en attente, ou quand rien n'est lu pendant 30 s alors que quelque chose attend, la connexion est fermée (code 4002, `slow-client`, dans le journal avec ce qui attendait). Le message que l'écrivain a pris et n'a pas fini d'envoyer attend lui aussi (`Outbox::stuck`, 2026-12-05) : sinon, quand le dernier message d'une rafale restait bloqué sur un socket plein, la file était vide et un client qui ne lisait rien n'était jamais fermé (le rouge de Windows dans la CI de la bêta 10, `remoteapi::outbox::tests`) ;
  - une connexion fermée parce qu'elle laissait trop de non lu (au-delà de la borne dure) ne transmet rien de sa file : elle part avec elle, et la session reprise ensuite commence par un `resync` après son `welcome` (ESC-99 : le téléphone qui reprenait sa session toutes les 10 s et redemandait la même conversation entière était refermé en boucle) ;
  - un **téléphone** ne reçoit pas de réponse de plus de 8 Mo (`PHONE_ANSWER`) : elle est refusée (`too-large`) au lieu d'être mise en file ; il lit une conversation par `conversation_page` (ESC-99) : les éléments qu'il montre seuls (messages, réponses, outils sans leur résultat, demandes), 60 par page par défaut, 200 et 512 Ko au plus, un texte coupé à 32 Ko, l'entrée d'un outil à ses champs courts, et la page qui finit sur une demande pour sa carte entière ;
  - 4 connexions par appareil, 16 en tout (`too-many-connections`), plus 4 places gardées pour la première connexion d'un appareil (ESC-654) : un appareil qui n'est pas connecté entre toujours, pour révoquer celui qui a pris les autres ;
  - 8 poignées de main en cours, en 10 s en tout (l'ouverture de la WebSocket et le `hello`) ; quand elles sont toutes prises, la plus ancienne est fermée pour la nouvelle (ESC-654 : des connexions muettes ne tiennent plus la porte, ni contre le propriétaire, ni contre un appairage) ;
  - sur la socket en TLS du serveur (son propre certificat, EX-0), 64 poignées TLS en cours, 8 d'une même source (une adresse, un réseau IPv6 de /64 ; un proxy de `--trust-proxy` n'a que la borne de toutes), chacune en 5 s (`TLS_HANDSHAKES`, `TLS_HANDSHAKES_PER_SOURCE`, `TLS_WAIT`). Au-delà, la plus ancienne est lâchée pour la nouvelle (`escouade_gate::turns`), celle de la même source quand sa part est pleine ; jamais la nouvelle refusée (SR8G-03 : avant, la 65ᵉ était fermée aussitôt, et des connexions qui ne disaient rien fermaient l'écoute https à tous). Une poignée lâchée ne compte pas comme ratée : elle ne devine rien. L'entrée des connecteurs suit la même règle pour ses 64 connexions en cours (`escouade_gate::entry`, `PENDING_PER_SOURCE`). Les essais : `https_tests::connections_that_say_nothing_past_the_tls_bound_never_keep_a_client_out`, `escouade-gate` (`tests/turns.rs`, `tests/entry.rs`) ;
  - les poignées de main ratées se comptent **par source** (ESC-654, SR1-04) : l'adresse de l'autre bout (127.0.0.1 pour la boucle locale et ce qui passe par un tunnel SSH ou un proxy, l'adresse d'une machine du tailnet ou du réseau de `--listen`), le pair du tunnel du téléphone. Au-delà de 20 dans la minute, les codes d'appairage de cette source sont refusés sans être lus (`pairing`, raison `wait`) jusqu'à la fin de la minute ; au-delà de 120 codes faux dans la minute, de toutes les sources, tout code l'est. Un **bon jeton passe toujours** : il fait 256 bits, il n'y a rien à deviner, et les échecs d'autres ne ferment plus la porte au propriétaire. **Seul ce qui devine un secret compte** (BC9-04, ESC-74) : un code faux, une preuve fausse (BC-2), un jeton faux, une clé de téléphone ou de navigateur illisible. Un refus d'`Origin`, de `Host`, de forme (une requête illisible, une tête trop longue, un premier message qui n'est pas une poignée de main) ou de méthode, une connexion qui ne dit rien à temps, ne devinent rien : ils restent dans le journal et ne comptent pas. Par `ssh -L`, toutes les connexions ont une seule source (127.0.0.1) : une page d'une autre origine ouverte dans le même navigateur fermait sinon l'appairage de la vraie page en ouvrant 21 WebSocket refusées ;
  - 256 appels en attente de réponse par connexion (`busy`) ; un appel en cours ou en attente sur sa file est **lâché quand sa connexion se ferme**, et donc quand son appareil est révoqué (ESC-654) : une commande asynchrone est arrêtée (son futur abandonné), une commande en attente derrière une autre sur sa file ne part plus ; une commande bloquante déjà partie va au bout de ce qu'elle fait (un fil ne s'arrête pas du dehors), sans réponse ;
  - ce que donne le client est borné et vérifié : le numéro de reprise (au-delà de la fin : la fin), 1024 terminaux par reprise, une session de 64 caractères au plus, 32 en-têtes de 64 et 8 Ko, un corps brut de 64 Mo au plus et de la longueur que dit son appel (`too-large`), 8 corps en attente ;
  - le journal ne dit ni jeton, ni session, ni contenu d'un terminal, ni argument : un texte du client n'y paraît que coupé à 80 caractères imprimables (le chemin refusé, la version).
- **Les corps bruts** : `fs_write_bytes` et `attach_chunk` prennent `remoteapi::Body` (la requête de Tauri pour l'IPC, les trames `Frame::Body` pour l'API, chacune de 16 Mo au plus) ; une réponse en octets de plus de 16 Mo arrive en parties (`Frame::ReplyPart`) ; `fs_write_bytes` et les fichiers joints (`attach_open`, `attach_chunk`, `attach_finish`, `attach_cancel`, `attach_discard`) sont servis.
- **Les essais** : Rust (`termlog_tests`, `remoteapi_tests` : la coupure pendant qu'un terminal écrit, la session d'un autre appareil, le client muet, la borne dure, les connexions, les poignées de main ratées, les appels en attente, les corps bruts, la file et les sessions seules ; `remoteapi::window`) ; Vitest (`transport.test.ts`, contre un faux serveur WebSocket) ; e2e : `ESCOUADE_E2E_REMOTE=1` lance la fenêtre sur l'API, la part « remote API » de la CI rejoue `app`, `conversation`, `terminal-height`, `kanban-pr`, `mcp` et `remote-cut` (la WebSocket fermée de force pendant qu'un terminal écrit).
- **Face à l'audit du serveur d'OshOEz (ESC-654)** : six constats de son rapport (données d'un tiers), vérifiés ici. Valaient chez nous et sont corrigés : l'appairage annulé par cinq codes faux, les échecs comptés pour tous, les poignées de main muettes qui tenaient la porte, un appel qui continuait après sa connexion (« Les bornes », ci-dessus, et « L'appairage », MS-1). Ne valaient pas : un appareil ne prend pas les 16 places (4 chacun, aucun appareil né d'un appareil depuis ESC-630) et la révocation par `escouade-server devices revoke` ne demande aucune place ; les transferts de fichiers sont des appels de la connexion, fermés avec elle ; le mot de passe du proxy gardé hors trousseau n'existe que sur la ligne 2.2 (ESC-595, ESC-653), et `remoteapi_tests::the_state_a_remote_client_gets_never_holds_the_proxy_s_password_apart_from_its_address` le garde hors de l'état d'un client distant au reversement ; le Referer ne fuit pas (les liens s'ouvrent dans le navigateur du système par `open_url`, sans Referer ; le Markdown met `noreferrer` ; l'API ne sert aucune page), et la page de la fenêtre dit quand même `<meta name="referrer" content="no-referrer">`, les pages des extensions de l'éditeur `Referrer-Policy: no-referrer`. Les essais : `remoteapi_tests` (`wrong_pairing_codes_never_end_the_code_that_waits`, `past_its_failures_a_source_s_codes_are_refused_unread_and_the_code_waits_on`, `wrong_tokens_never_shut_the_door_on_a_right_one`, `handshakes_that_say_nothing_never_keep_the_door_shut`, `a_device_not_connected_finds_a_place_kept_for_it_and_revokes_the_one_that_took_them`, `a_call_that_never_ends_is_let_go_when_its_connection_closes`, `revoking_a_device_lets_go_of_its_calls_under_way_and_waiting`, sur les commandes de test `__test_hang` et `__test_hold` de `remoteapi::test_commands`, en `#[cfg(test)]` seulement), `server_tests::wrong_pairing_codes_leave_the_code_waiting`, les tests du crate `escouade-vsx`, Vitest (`referrer.test.ts`, `servers.test.ts`).

### Le classement des commandes (ESC-478)

Chaque commande du cœur est écrite une fois (`#[tauri::command]` dans `commands.rs`), puis rangée dans une des quatre classes de la liste unique, `src-tauri/src/remoteapi/list.rs` : l'IPC de Tauri et l'API distante sont faits tous deux de cette liste. Un test (`remoteapi_tests`) vérifie que toute commande écrite y est, et que cette section dit la même classe que la liste.

**Ajouter une commande** : l'écrire dans `commands.rs` avec `#[tauri::command]`, comme avant, puis mettre son nom dans sa classe et sa portée de `remoteapi/list.rs` (`served(computer)`, `served(phone)`…), et ici : une puce par commande, à sa place dans l'ordre alphabétique de sa classe (deux tickets qui ajoutent chacun une commande ne touchent pas la même ligne), suivie de « · téléphone » quand un téléphone peut l'appeler (« Les portées des appareils », plus bas).

#### Servies telles quelles

Elles agissent sur le cœur, quelle que soit la machine du client :

- `account_add_machine`
- `account_create`
- `account_key`
- `account_machine`
- `account_models_refresh`
- `account_remove`
- `account_reorder`
- `account_shareable`
- `account_sign_in_ended`
- `account_status`
- `account_update`
- `agent_branch_switch`
- `agent_folder_create`
- `agent_folder_delete`
- `agent_folder_fold`
- `agent_folder_move`
- `agent_folder_principal`
- `agent_folder_rename`
- `agent_git_sync`
- `agent_habits` · téléphone : « Nouvel agent » du téléphone (MO-10) : ce que le projet fait d’habitude, sans Bypass
- `agent_launch` · téléphone : « Lancer l’agent » du téléphone (MO-10) : jamais en Bypass, son premier message et ses fichiers
- `agent_local_bytes`
- `agent_local_image`
- `agent_logout`
- `agent_merge_check`
- `agent_no_pr`
- `agent_pr_detail`
- `agent_pr_fix`
- `agent_pr_log`
- `agent_pr_open`
- `agent_pr_propose`
- `agent_pr_rerun`
- `agent_prepare_launch`
- `agent_prs_refresh`
- `agent_signed_in`
- `agent_terminal`
- `answer_edit` : la relecture en direct (LR-3, ESC-55) : une demande d’éditer acceptée depuis l’éditeur, des blocs écartés (Claude Code : l’entrée recalculée et une note ; les autres : un refus qui dit quoi garder)
- `answer_permission` · téléphone
- `answer_question` · téléphone
- `archive_agent`
- `autopilot_resume`
- `back_to_previous_account`
- `back_up_now`
- `backups_view`
- `barrier_repair`
- `barrier_status`
- `barrier_take_ownership`
- `board_capacity`
- `board_glance` · téléphone : l’onglet Kanban du téléphone (MO-7) : les projets, les nombres des colonnes et les tickets d’un projet, sans leur texte
- `board_set`
- `branch_check`
- `branch_create`
- `branch_delete`
- `branch_list`
- `branch_switch`
- `branches_merged`
- `cancel_restore`
- `cancel_resume`
- `car_agents` · téléphone : la liste de la voiture (CAR-1, ESC-723 ; ESC-727) : l’Overseer en tête, les chefs d’escouade, puis les agents qui t’attendent, qui travaillent ou sont au repos, sans texte de message
- `car_voice_close` · téléphone : le téléphone raccroche l’appel de la voiture (CAR-3, ESC-725)
- `car_voice_get` : « La voix en voiture, sur Travail » (CAR-3) : qui entend et qui parle dans les appels de la voiture sur ce cœur, les services dont la clé y est gardée (jamais une clé)
- `car_voice_interrupt` · téléphone : « Arrêter » coupe la lecture de l’appel de la voiture, qui réécoute (CAR-4, ESC-726)
- `car_voice_key_delete` : la clé d’un service de voix oubliée sur ce cœur (CAR-3)
- `car_voice_key_set` : la clé d’un service de voix gardée sur ce cœur pour la voiture (CAR-3) : sur un serveur, dans son fichier de secrets ; jamais rendue, jamais au journal
- `car_voice_open` · téléphone : un appel de la voiture (CAR-3, ESC-725) : la session de voix du cœur, le son en Opus sur son canal, dans les deux sens ; un appel à la fois par appareil
- `car_voice_set` : qui entend (Whisper sur ce cœur, ou un service) et qui parle (Piper, ou un service) dans les appels de la voiture (CAR-3)
- `ci_detail`
- `ci_job_log`
- `ci_log_to_agent`
- `ci_refresh`
- `ci_rerun`
- `claude_found`
- `claude_memory_offer`
- `claude_memory_take`
- `claude_sides`
- `claude_update_status`
- `clean_worktrees`
- `clone_jobs` · téléphone : les clonages suivis (MO-10), où chacun en est, prêt ou pourquoi il a échoué
- `clone_repo`
- `clone_start` · téléphone : « Cloner un dépôt » suivi (MO-10) : la progression poussée sur un canal, le projet créé une fois prêt
- `closed_projects`
- `code_search`
- `commit_direct`
- `commit_preview`
- `commit_propose`
- `compare_backup`
- `continue_on_engine`
- `conversation_page` · téléphone : une conversation par pages bornées, allégée de ce que le téléphone ne montre pas (ESC-99)
- `crash_resume` · téléphone : « Reprendre » un agent coupé par un arrêt brutal, ou tous (ESC-81), un à la fois
- `create_agent`
- `create_agent_on_branch`
- `create_agent_on_pr`
- `data_dir`
- `delete_agent`
- `delete_loss` : ce que perdrait la suppression qu’un agent demande (PR 44, ESC-511), lu par git sur la machine du cœur
- `device_car_state` · téléphone : le téléphone dit que l’utilisateur conduit, ou non (CAR-1, ESC-723) : en mémoire, éteint seul après 15 minutes
- `discover_act`
- `discover_view`
- `dismiss_crash` · téléphone : « Fermer » l’annonce d’un arrêt brutal (ESC-81)
- `dismiss_recovery`
- `duplicate_agent`
- `effective_workflows`
- `engine_order_set`
- `engines`
- `engines_declared`
- `engines_found_now`
- `engines_off_now`
- `erase_closed_project`
- `favorite_model_set`
- `feature_offer` : la proposition d’une fonctionnalité coupée à montrer maintenant (F-3, ESC-558), celle du cœur ; jamais pendant le tour d’un agent que le client montre (`visible`)
- `feature_offer_act`
- `feature_offers`
- `features_tour_act`
- `features_tour_view`
- `file_suggestions`
- `forge_check`
- `forge_connect`
- `forge_disconnect`
- `forge_guess`
- `forge_token_page`
- `forges`
- `forget_repo`
- `fs_base`
- `fs_browse` · téléphone : « Un dossier du serveur », aussi depuis le téléphone (MO-10) ; pour un téléphone, borné au dossier personnel du compte du cœur et aux dossiers des projets (ESC-951 : chemins résolus, liens compris, et pas de dossier au-dessus d'eux), un poste parcourt toute la machine
- `fs_create`
- `fs_delete`
- `fs_mkdir`
- `fs_read`
- `fs_read_bytes`
- `fs_rename`
- `fs_stat`
- `fs_tree`
- `fs_write`
- `fs_write_bytes`
- `get_commands`
- `get_conversation` · téléphone
- `get_conversation_page`
- `get_workflow_tracks`
- `get_workflows`
- `git_branches`
- `git_diff`
- `git_diff_refs`
- `git_discard`
- `git_fetch`
- `git_files`
- `git_log`
- `git_project_diff`
- `git_pull`
- `git_push`
- `git_show`
- `git_user_name`
- `harness_agree` : « Autoriser » ou « Refuser » la commande d’un harness d’un plugin tiers (SEC-01, ESC-589) : le geste de l’utilisateur, depuis le client qui lance
- `harness_enable_in`
- `harness_install` : « Installer » d’un harness absent (ESC-733) : la commande du manifeste de son plugin pour le système du cœur (un serveur : le sien, jamais celui du poste), lancée sur sa machine dans son HOME (`/data` dans l’image), jamais en root ; d’un poste seulement (la fenêtre, ou un appareil de la portée `computer` : refusée à un téléphone, vérifiée encore dans la commande) ; chaque départ, refus et fin écrit dans `harness-installs.jsonl` des données
- `harness_install_status` : où en est le dernier « Installer » d’un harness (ESC-733) : sa sortie au fil de l’eau, sa fin, son code
- `harness_launch_ask` : la commande entière d’un harness d’un plugin tiers (SEC-01, ESC-589), lue sur le cœur qui la lancerait
- `harness_launches` : les harness tiers qui attendent l’accord ou que « Harness des plugins tiers » refuse, sur le cœur
- `harness_plugin_of`
- `harness_scope`
- `host_notification_click`
- `http_ready`
- `inbox_answer` · téléphone : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur ; les fichiers de la réponse arrivent par `attach_*`, en octets bruts
- `inbox_closing` : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur
- `inbox_delegate` · téléphone : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur
- `inbox_erase_closed_files` : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur : les fichiers effacés sont ceux du cœur
- `inbox_file` · téléphone : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur : une part d’un fichier en base64, pour la fenêtre
- `inbox_file_bytes` · téléphone : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur : un fichier entier en octets bruts (trames binaires, en parties au-delà de 16 Mo, ESC-495)
- `inbox_get` · téléphone : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur
- `inbox_list` · téléphone : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur
- `inbox_reopen` · téléphone : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur
- `inbox_seen` · téléphone : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur
- `inbox_snooze` · téléphone : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur
- `inbox_track` : la boîte « À toi » (ESC-510) : ce que la fenêtre seule voit de la boîte (ouverte, « Comparer en grand », un fichier regardé), compté sur le cœur dont c’est la boîte
- `inbox_view_act` · téléphone : la boîte « À toi » (ESC-513) : le geste d’une vue est celui de sa source (permission, ticket, décision, docs), sur l’état du cœur
- `inbox_view_reopen` · téléphone : la boîte « À toi » (ESC-557) : « Remettre dans la boîte » une vue que le chef a prise en charge ou cochée réglée, sur l’état du cœur
- `inbox_view_snooze` · téléphone : la boîte « À toi » (ESC-513) : « Plus tard » sur une vue, gardé dans l’état durable du cœur
- `inbox_views` · téléphone : la boîte « À toi » (ESC-513) : ce qu’Escouade y verse de lui-même, lu dans l’état du cœur à chaque lecture
- `inbox_weight` : la boîte « À toi » (ESC-509) : l’écran du téléphone, servi sur le cœur
- `integrate_base`
- `integration_connect`
- `integration_containers`
- `integration_disconnect`
- `integration_import`
- `integration_issues`
- `integration_resync`
- `integration_states`
- `interrupt` · téléphone
- `isola_approve`
- `isola_config`
- `isola_down`
- `isola_services`
- `mcp_activity`
- `mcp_clear_activity`
- `mcp_declare_status`
- `mcp_manual_command`
- `mcp_set_enabled`
- `mcp_status`
- `memory_forget`
- `memory_list`
- `merge_agent`
- `merge_agent_repos`
- `message_subagent`
- `offline_state` · téléphone : « Mode hors ligne » (ESC-596) : celui du cœur, dont les flux s’arrêtent, et la stratégie de sa machine
- `onboarding_act`
- `onboarding_need`
- `onboarding_offers`
- `onboarding_view`
- `overseer_revoke`
- `overseer_send` : `origin` (`typed`, `dictated`, `car`) dit par l’appelant, à la place de `said` (CAR-1)
- `overseer_undo`
- `overseer_view`
- `overview_prs`
- `phone_check` : Réglages › Téléphone (ESC-567) : le réseau revu (la box, l'adresse publique, Tailscale)
- `phone_pair_qr` : le QR code d’un téléphone (ESC-570) : 10 minutes, un téléphone, son pair qui attend et un code de la portée « téléphone » ; la fenêtre et les appareils « poste »
- `phone_remove` : Réglages › Téléphone (ESC-567) : un téléphone retiré du tunnel, ses connexions coupées, l’appareil qui lui est lié révoqué (ESC-630)
- `phone_rotate_key` : Réglages › Téléphone (ESC-567) : la clé du tunnel changée, chaque téléphone à appairer de nouveau
- `phone_set` : Réglages › Téléphone (ESC-567) : l'accès allumé ou éteint, son port UDP, Tailscale ; refusé par la stratégie
- `phone_status` : Réglages › Téléphone (ESC-567) : l'état du tunnel, du port, de la box, de l'adresse publique, de Tailscale
- `plugin_approve_commands`
- `plugin_discard`
- `plugin_icon`
- `plugin_inspect_git`
- `plugin_inspect_seed`
- `plugin_inspect_store`
- `plugin_install`
- `plugin_install_seed`
- `plugin_need_engine`
- `plugin_profile_delete`
- `plugin_profile_save` : les profils d'un plugin (ESC-530), gardés par le cœur
- `plugin_profile_secret` : le secret d'un profil, au trousseau (ou dans le fichier) de la machine du cœur, comme `plugin_set_secret`
- `plugin_profile_secret_move` : « Déplacer vers le trousseau » d'un secret de profil gardé dans le fichier (ESC-879), sur la machine du cœur, comme `plugin_secret_move`
- `plugin_profile_secrets`
- `plugin_project_set` : les réglages d'un plugin par projet (ESC-530), gardés par le cœur
- `plugin_project_write` : écrit le `.escouade.yml` du projet, dans son dossier sur la machine du cœur
- `plugin_remove`
- `plugin_run`
- `plugin_secret_move` : les secrets des plugins gardés dans un fichier (ESC-499) : le fichier et le trousseau de la machine du cœur
- `plugin_secrets`
- `plugin_seed_offers`
- `plugin_set_enabled`
- `plugin_set_permission`
- `plugin_set_project`
- `plugin_set_secret`
- `plugin_set_setting`
- `plugin_start`
- `plugins_auto_failed`
- `plugins_check_updates`
- `plugins_list`
- `pr_candidates`
- `pr_commit_files`
- `pr_contents`
- `pr_control`
- `pr_detail`
- `pr_log`
- `pr_merge`
- `pr_pending`
- `pr_pending_change`
- `pr_rerun`
- `pr_review_discard`
- `pr_review_note`
- `pr_review_send`
- `pr_review_start`
- `pr_review_submit`
- `pr_reviews`
- `pr_write`
- `private_network_accept` : Réglages du projet › Réseau privé (RP-5, ESC-601) : la liste que propose le `.escouade.yml` d'un projet acceptée par son empreinte ; à un poste seulement, jamais par un outil MCP (R5)
- `private_network_journal` : Réglages de l'espace › Réseau privé (RP-4, ESC-600) : le journal de la porte, ses 1 000 dernières connexions, jamais le contenu ni un jeton
- `private_network_pair` : Réglages de l'espace › Réseau privé (RP-4) : le code d'appairage d'un connecteur (8 lettres, 10 minutes, une fois) et l'adresse de l'entrée ; à un poste seulement, refusé par `servers.privateNetwork`
- `private_network_project` : Réglages du projet › Réseau privé (RP-4, RP-5) : la liste d'un projet, ses hôtes et leur connecteur, ce que propose son `.escouade.yml` et son empreinte, ce que son équipe impose
- `private_network_remove` : Réglages de l'espace › Réseau privé (RP-4) : un connecteur retiré, sa clé effacée, son canal fermé, sa trace gardée ; à un poste seulement
- `private_network_set_project` : Réglages du projet › Réseau privé (RP-4) : la liste d'un projet écrite, dans le plafond connu de chaque connecteur ; à un poste seulement, jamais par un outil MCP (R5)
- `private_network_status` : Réglages de l'espace › Réseau privé (RP-4) : servi ou non, la stratégie, l'entrée, la porte, les connecteurs et leur état, les codes qui attendent (jamais le code), les retirés
- `project_code_host`
- `project_environments`
- `project_environments_read`
- `project_link_team_board`
- `project_logo`
- `project_prs`
- `project_prs_watch`
- `project_repo_band_dismiss` : « Plus tard » sur la bande qui demande la confiance des réglages d’agent du dépôt (ESC-933)
- `project_repo_trust` : Réglages › Projets › Équipe, « Réglages d’agent du dépôt » (ESC-933) : la confiance donnée ou reprise ; donnée avec `fingerprint`, l’empreinte de ce qui a été montré, refusée si les fichiers ont changé depuis (ESC-945, argument facultatif ajouté)
- `project_set_part` : Réglages › Projets › Parties du projet (ESC-658) : le choix du poste pour une partie du projet, refusé quand son équipe l’impose
- `project_set_team`
- `project_team_hint_dismiss`
- `project_team_pour`
- `project_team_pour_preview`
- `push_web_state` · téléphone : les notifications de la PWA (ESC-6) : la clé VAPID du serveur, l’abonnement gardé ; l’appareil d’un navigateur seul
- `push_web_subscribe` · téléphone : l’abonnement Web Push de cet appareil (ESC-6), vers un service de push connu seulement
- `push_web_unsubscribe` · téléphone : « Couper les notifications » (ESC-6)
- `receive_board` : « Envoyer sur un serveur… » (ESC-8) : les tickets d’un poste faits sur ce serveur par leurs clés, comme ceux de l’utilisateur (son identité adoptée quand la sienne était tirée au hasard), leurs dépendances faites siennes ; d’un poste seulement, journalisé, jamais un outil MCP
- `receive_bundle` : « Envoyer sur un serveur… » (ESC-8) : le bundle git d’un dépôt sans origin, en corps brut (60 Mo au plus), gardé jusqu’à son clone ; d’un poste seulement, journalisé
- `receive_file` : « Envoyer sur un serveur… » (ESC-8) : un fichier joint d’un ticket arrivé, en corps brut (`x-ticket`, `x-file`), seulement un que le ticket liste et qui n’est pas encore là (20 Mo au plus) ; d’un poste seulement, journalisé
- `receive_probe` : « Envoyer sur un serveur… » (ESC-8) : « Déjà sur {serveur} » (même origin, ou un projet que cet appareil a déjà envoyé), sinon le dossier où va le clone ; d’un poste seulement, journalisé
- `receive_project` : « Envoyer sur un serveur… » (ESC-8) : le dépôt cloné avec les clés du serveur (son origin, sur sa branche) ou depuis un bundle, le projet fait avec les réglages du poste ; un accès refusé rendu comme tel, avec l’hôte ; d’un poste seulement, journalisé
- `refine_workflows`
- `refresh_repos`
- `refresh_usage`
- `refresh_workflows`
- `refuse_delete` : la suppression qu’un agent demande, refusée sur sa carte (ESC-511)
- `remote_device_revoke` : Réglages de l’espace › Appareils (ESC-539) : un appareil appairé au cœur retiré avec ceux nés de lui, ses connexions fermées ; l’auteur pris de la connexion (ESC-630)
- `remote_devices` : Réglages de l’espace › Appareils (ESC-539) : les appareils appairés au cœur
- `remote_image` · téléphone
- `remote_pair_code` : un code d’appairage de 10 minutes, donné à la fenêtre du cœur et aux appareils de la portée « poste » ; refusé à un téléphone (ESC-630, ESC-570)
- `remove_project`
- `remove_workflow_file`
- `rename_agent`
- `reorder_projects`
- `restart_agent_process`
- `restore_backup`
- `resume_on_account`
- `review_bytes` : la relecture en direct (LR-6, ESC-58) : les octets d’un fichier du tour au début du tour ou maintenant (une image avant / après), en trames binaires, jamais en base64
- `review_keep` : la relecture en direct (LR-1, ESC-53) : un bloc du tour d’un agent gardé (ou tous ceux d’un fichier), rien ne change sur le disque
- `review_keep_all` : la relecture en direct (LR-5, ESC-57) : « Tout garder », chaque fichier du tour gardé entier à l’empreinte que la fenêtre a montrée ; un fichier écrit depuis, ou modifié hors du tour, reste à relire
- `review_note` : la relecture en direct (LR-4, ESC-56) : le texte de la note des refus d’un fichier, dans la langue des textes pour l’agent, que la fenêtre garde dans l’outbox de l’agent
- `review_proposal` : la relecture en direct (LR-3, ESC-55) : la demande d’éditer qui attend, le fichier actuel et le contenu proposé de chacun de ses fichiers, avec leurs blocs
- `review_refuse` : la relecture en direct (LR-1, ESC-53) : un bloc (ou le fichier) défait sur le disque par le cœur de la machine des fichiers, seulement si l’empreinte vue par le client tient
- `review_send` : la relecture en direct (LR-4, ESC-56) : la note des refus envoyée à l’agent comme un message pendant son tour (jamais une interruption), son élément marqué `origin: "review"`
- `review_start` · téléphone : la relecture en direct (LR-2, ESC-54) : le contenu du début du tour d’un fichier, le côté gauche du diff du tour dans l’éditeur (null pour un nouveau fichier) ; servi au téléphone en lecture (LR-6)
- `review_turn` · téléphone : la relecture en direct (LR-1, ESC-53) : les fichiers du tour d’un agent, +N −M, leurs blocs, leur état et leur empreinte ; servi au téléphone en lecture (LR-6 : la liste du tour et le diff d’un fichier, garder et refuser restant au poste)
- `review_undo` : la relecture en direct (LR-1, ESC-53) : « Annuler » d’un refus, 10 s (un nouveau fichier supprimé : la session)
- `run_held_setup`
- `run_start`
- `save_settings`
- `scheduled_accept`
- `scheduled_create`
- `scheduled_delete`
- `scheduled_pause`
- `scheduled_preview`
- `scheduled_update`
- `search_conversations` · téléphone
- `search_spec_docs` : la spec et les décisions d’un projet dans Ctrl K (ESC-845) : `.escouade/spec` et `.escouade/decisions` lus dans le dossier du projet, sur la machine du cœur
- `secrets_file` : les secrets des plugins gardés dans un fichier (ESC-499) : le fichier et le trousseau de la machine du cœur
- `secrets_file_remove` : les secrets des plugins gardés dans un fichier (ESC-499) : le fichier et le trousseau de la machine du cœur
- `send_bundle` : « Envoyer sur un serveur… » (ESC-8) : le dépôt d’un projet sans origin en bundle git (60 Mo au plus), en octets
- `send_export` : « Envoyer sur un serveur… » (ESC-8) : le Kanban qui part, les colonnes choisies, ses tickets sans ce qui est du poste (agent, compte, intégration, PR, partage)
- `send_file` : « Envoyer sur un serveur… » (ESC-8) : les octets d’un fichier joint d’un ticket qui part, un que le ticket liste seulement
- `send_mark` : « Déplacer » (ESC-8) : chaque ticket envoyé est « Sur {serveur} » ici et ne se lance plus
- `send_message` · téléphone : `origin` (`typed`, `dictated`, `car`) dit par l’appelant (CAR-1)
- `send_plan` : « Envoyer sur un serveur… » (ESC-8) : ce que l’écran dit avant l’envoi (origin et branche, commits non poussés, tickets par colonne, réglages copiés, identité)
- `send_push` : « Pousser d’abord » (ESC-8) : la branche du projet poussée sur son origin
- `sent_file_bytes` · téléphone
- `sent_files`
- `server_backup_end` : « Sauvegarder le serveur » (ESC-35) : la sauvegarde lâchée, ce qu’elle a gardé, journalisée ; d’un poste seulement, jamais d’un téléphone
- `server_backup_read` : « Sauvegarder le serveur » (ESC-35) : le morceau suivant de l’archive, brut ; d’un poste seulement, jamais d’un téléphone
- `server_backup_start` : « Sauvegarder le serveur » (ESC-35) : le serveur s’archive en marche, son état enregistré d’abord, journalisé ; d’un poste seulement, jamais d’un téléphone
- `server_logs` : la fin du journal du serveur (ESC-1), ses dernières lignes (200, 1000 au plus) ; d’un poste seulement, jamais d’un téléphone
- `server_overview` : l’état du serveur (ESC-1) : sa version, depuis quand il tourne, son API, ce qui le lance (Docker, Coolify, systemd), ses agents en tour, ses appareils ; d’un poste seulement
- `server_restore_cancel` : « Restaurer une sauvegarde » (ESC-78) : la restauration lâchée avant sa fin, rien gardé à part, journalisée; d’un poste seulement, jamais d’un téléphone
- `server_restore_check` : « Restaurer une sauvegarde » (ESC-78) : le serveur est-il neuf (ni projet ni agent), ce qui le relance, la place libre; d’un poste seulement, jamais d’un téléphone
- `server_restore_finish` : « Restaurer une sauvegarde » (ESC-78) : l’archive vérifiée en entier puis écrite à part, le serveur redémarré pour basculer, journalisée; d’un poste seulement, jamais d’un téléphone
- `server_restore_start` : « Restaurer une sauvegarde » (ESC-78) : refusée sur un serveur en usage, la place vérifiée, journalisée; d’un poste seulement, jamais d’un téléphone
- `server_restore_status` : « Restaurer une sauvegarde » (ESC-78) : la dernière restauration, faite ou défaite, ce qu’elle a remis; d’un poste seulement, jamais d’un téléphone
- `server_restore_write` : « Restaurer une sauvegarde » (ESC-78) : les octets de l’archive, bruts, écrits à part (en-tête `x-restore`); d’un poste seulement, jamais d’un téléphone
- `server_team_overseer` : l’Overseer d’équipe de cette machine (ESC-34) : son réglage (`teams/overseer.json`) et ce qu’il fait (`teamoverseer::status_text_for`, les mots de la fenêtre) ; d’un poste seulement
- `server_team_overseer_set` : « Allumer… », « Éteindre… », « Arrêter… » l’Overseer d’équipe de cette machine (ESC-34), avec son harness et son modèle, comme `team overseer on|off|stop` ; d’un poste seulement, journalisé
- `server_team_pair` : « Entrer dans l’équipe comme machine » (ESC-34) : la demande de `team pair` laissée au serveur (`teampair::ask`), son id rendu ; d’un poste seulement, journalisée sans le code
- `server_team_pair_answer` : la réponse du serveur à cette demande, une fois venue (l’équipe et les six mots, ou pourquoi non) ; d’un poste seulement
- `server_team_pair_cancel` : la demande retirée tant que le serveur ne l’a pas prise ; d’un poste seulement
- `server_update_start` : « Mettre à jour le serveur » (ESC-702) : le serveur posé à une version signée, jamais plus ancienne, redémarré au repos ; d’un poste seulement, jamais d’un téléphone
- `server_update_state` : la mise à jour du serveur (ESC-702) : sa version, celle trouvée, l’automatique et le canal, la commande de l’image
- `set_agent_account`
- `set_agent_no_warm` : « Ne pas garder chaud » (ESC-981)
- `set_agent_options`
- `set_agent_view`
- `set_project_logo_bytes`
- `set_remote_control`
- `set_ui`
- `set_workflow_removed`
- `shared_resolve`
- `shared_trust`
- `shared_unkeep`
- `shared_write`
- `space_glance` · téléphone : « Partout » et l'aiguillage de la barre de titre (ESC-539, ESC-732) : ce qui attend sur le cœur, lu par la connexion de chaque espace
- `ssh_config_remove` : un hôte retiré du bloc d’Escouade de `~/.ssh/config` du cœur (ESC-4) ; d’un poste seulement, journalisé
- `ssh_config_save` : un hôte du bloc d’Escouade de `~/.ssh/config` du cœur (ESC-4), écrit entre ses marqueurs, les lignes de l’utilisateur jamais touchées ; d’un poste seulement, journalisé
- `ssh_host_accept` : « Accepter » un hôte lu (ESC-4) : ses clés écrites dans `known_hosts` telles qu’elles ont été montrées ; d’un poste seulement, journalisé
- `ssh_host_remove` : « Retirer » une ligne de `known_hosts` du cœur (ESC-4) ; d’un poste seulement, journalisé
- `ssh_host_scan` : « Ajouter un hôte » (ESC-4) : ses clés lues (`ssh-keyscan`, ou par la porte pour un hôte d’un réseau privé) et montrées par leur empreinte, rien d’écrit ; d’un poste seulement, journalisé
- `ssh_key_delete` : « Supprimer » une clé de `~/.ssh` du cœur (ESC-4), refusé tant qu’un hôte du bloc la prend ; d’un poste seulement, journalisé
- `ssh_key_generate` : « Générer une clé » (ESC-4) : ed25519 sans phrase de passe dans `~/.ssh` du cœur (`/data/.ssh` dans l’image) ; rend la clé publique, jamais la privée ; d’un poste seulement, journalisé
- `ssh_key_import` : « Importer une clé » (ESC-4) : une clé privée collée par un poste (par son tunnel), écrite en `0600` et jamais relue, une clé chiffrée refusée ; d’un poste seulement, journalisé sans la clé
- `ssh_key_use_for` : « Utiliser pour… » (ESC-10) : une clé liée à un hôte dans le bloc de la config ; d’un poste seulement, journalisé
- `ssh_state` : Réglages de l’espace › Clés SSH (ESC-4) : les clés du cœur par leur moitié publique, ses hôtes connus, le bloc de sa config et le réseau privé ; d’un poste seulement, jamais un outil MCP
- `ssh_test` : « Tester » (ESC-4) : `ssh -v -T` (un refus dit pourquoi, ESC-10) depuis la machine du cœur, son résultat dit simplement, par la porte pour un hôte d’un réseau privé ; d’un poste seulement, journalisé
- `stats`
- `stop_bg_task`
- `stop_subagent`
- `store_refresh`
- `store_suggestions`
- `store_view`
- `subagent_transcript` · téléphone
- `subscribe` · téléphone
- `suggest_run_commands`
- `suggest_worktree_steps`
- `target_cis`
- `task_output` · téléphone
- `team_ask_by_code` : « Demander à entrer » (MT-6) : la demande liée au code, le nom et le mot scellés pour les administrateurs
- `team_ask_cancel` : « Annuler la demande » (MT-6)
- `team_ask_drop` : « Demander à l’opérateur de la retirer » (MT-10, ESC-869) : l’entrée qui bloque l’équipe ou un projet, signalée par un de ses administrateurs
- `team_audit`
- `team_audit_exports`
- `team_audit_inscribe_server` : « Inscrire la clé du serveur » (MT-10) : sa clé d’audit lue sur le serveur, inscrite au registre par un administrateur
- `team_audit_machine`
- `team_audit_machine_set`
- `team_audit_server_key`
- `team_audit_switch`
- `team_breaker_lift`
- `team_breaker_online`
- `team_breaker_set`
- `team_breakers`
- `team_breakers_retry`
- `team_code_card` : « Rejoindre avec un code » (MT-6) : l’équipe que le code ouvre, avant de rien demander
- `team_confirm_words`
- `team_cost_notice`
- `team_costs`
- `team_costs_ack`
- `team_costs_send`
- `team_costs_untold`
- `team_create`
- `team_dismiss_snapshot`
- `team_docs_choose`
- `team_docs_status`
- `team_escrow_new`
- `team_forget`
- `team_forget_server` : « Retirer le serveur » (MT-3, ESC-862) : ses équipes et la clé de l’appareil pour ce serveur effacées de ce poste, le compte gardé dans ses équipes
- `team_home` : « Ramener en local » (MT-0, ESC-858) : le projet d'équipe écrit dans son dossier depuis la copie du poste (tickets en `.escouade/tickets/<id>.yml` aux ids gardés, spec, décisions, documents, mémoire avec sa provenance), puis son Kanban rendu local ; le serveur n'est ni lu ni écrit
- `team_home_preview` : la confirmation de « Ramener en local » (MT-0) : ce qui serait écrit, ce qui se perd ; rien n'est fait
- `team_invite`
- `team_join`
- `team_join_preview`
- `team_list`
- `team_members`
- `team_memory_decide`
- `team_memory_decide_removal`
- `team_memory_lift`
- `team_memory_of_ticket`
- `team_memory_quarantine`
- `team_memory_set_review`
- `team_memory_view`
- `team_overseer_retry` · téléphone
- `team_overseer_say` · téléphone : un message au fil de l'équipe, signé par l'appareil du cœur (OE-4)
- `team_overseer_switch`
- `team_overseer_thread` · téléphone : l'écran « Overseer d'équipe » (OE-4)
- `team_overseer_undo` · téléphone : « Annuler », pour l'auteur de la demande ou un administrateur
- `team_overseer_withdraw` · téléphone : « Retirer », pour son auteur ou un administrateur
- `team_own_device`
- `team_pair_cancel`
- `team_pair_join`
- `team_pair_start`
- `team_pair_step`
- `team_plugin_dismiss`
- `team_plugin_inspect`
- `team_plugin_revoke`
- `team_plugin_sign`
- `team_plugins`
- `team_plugins_all`
- `team_plugins_retry`
- `team_project_accept_board`
- `team_project_answer` : la réponse d'un administrateur au projet qu'un membre propose (TU-3, ESC-62) : « Accepter » (son Kanban fait et le projet écrit dans la liste), « Restreindre l'accès… » (les membres choisis, celui qui propose toujours dedans) ou « Refuser » (une raison facultative) ; refusée à un membre et à l'auteur de la proposition
- `team_project_asks` : les projets que des membres proposent et qui attendent la réponse de cet administrateur (TU-3), toutes équipes, tels que le poste les a lus
- `team_project_put`
- `team_project_remove`
- `team_projects`
- `team_projects_retry`
- `team_refuse`
- `team_remove_snapshot`
- `team_server_account` : le compte de l’appareil sur un serveur (MT-3, `GET /v2/me`) : ses appareils, ses équipes et celles de ce poste
- `team_settings`
- `team_settings_check`
- `team_settings_consent`
- `team_settings_cosign`
- `team_settings_propose`
- `team_settings_retry`
- `team_settings_seen`
- `team_settings_withdraw`
- `team_share` : « Partager avec l'équipe » (TU-1, ESC-60) : la liste de l'équipe, le rattachement, le Kanban et le versement enchaînés, chaque étape rejouable, l'avancement émis (`teamShare`) ; les suites (commit de `.escouade.yml`, `git rm` de `.escouade/tickets/`) rendues, jamais faites ; refusé à un membre
- `team_share_follow_ups` : les suites d'un partage (TU-4, ESC-63) : `.escouade.yml` à commiter (son diff), `.escouade/tickets/` à retirer du dépôt ; relues quand la bulle de « Partager » s'ouvre, rien n'est fait
- `team_share_preview` : l'aperçu du partage (TU-1) : l'adresse lue des remotes, ce que verserait « Verser », le nombre de membres, ce qui bloque et pourquoi
- `team_share_propose` : « Proposer à l'équipe » (TU-3, ESC-62) : un membre propose le projet entier (son nom, l'adresse de ses dépôts, ce que l'aperçu coche, en nombres) ; rien d'autre ne part avant la réponse ; acceptée, le poste du membre fait `team_share` seul (événement `teamProposal`)
- `team_share_resume` : « Reprendre le partage » (TU-1) : un partage arrêté (hors ligne, refus du serveur) repris là où il s'est arrêté
- `team_sync`
- `team_sync_status`
- `telemetry_set`
- `term_kill`
- `term_report`
- `term_resize`
- `term_spawn`
- `term_write`
- `test_recipe_approve`
- `test_run_start`
- `ticket_approve` · téléphone
- `ticket_create` · téléphone
- `ticket_delete`
- `ticket_dismiss`
- `ticket_finish_anyway`
- `ticket_hide`
- `ticket_images` · téléphone
- `ticket_pr_back_to_todo`
- `ticket_pr_fix_ci`
- `ticket_pr_fix_reviews`
- `ticket_pr_merge`
- `ticket_pr_stop_waiting`
- `ticket_pr_update_branch`
- `ticket_prioritize`
- `ticket_prs_refresh`
- `ticket_reject` · téléphone
- `ticket_resolve_conflict` · téléphone
- `ticket_resume` · téléphone
- `ticket_set_target`
- `ticket_share`
- `ticket_spec` : « Ce qui change » (ESC-846) : les pages de la spec que le travail du ticket change, et leur diff
- `ticket_start` · téléphone
- `ticket_take_back` : « Reprendre ici » (ESC-8) : un ticket envoyé avec « Déplacer » est de nouveau du poste
- `ticket_team_accept`
- `ticket_team_assign`
- `ticket_team_handoff`
- `ticket_team_handoff_cancel`
- `ticket_team_handoff_engines`
- `ticket_team_handoff_plan`
- `ticket_team_handoff_take`
- `ticket_team_local`
- `ticket_team_resume`
- `ticket_team_settle`
- `ticket_update`
- `tui_asks_trust`
- `update_project`
- `vectors_model`
- `vectors_model_cancel`
- `vectors_model_delete`
- `vectors_model_download`
- `vsx_card`
- `vsx_file`
- `vsx_files`
- `vsx_image`
- `vsx_install`
- `vsx_installed`
- `vsx_remove`
- `vsx_search`
- `vsx_set_enabled`
- `vsx_set_theme`
- `vsx_updates`
- `wake_remote` : « Réveiller » (ESC-544) : l'agent démarre sur le cœur, comme un autre
- `warm_agent`
- `workflow_refine_plan`

#### Du poste seulement

Refusées à distance avec l'erreur `desk-only` : le client les fait chez lui.

- `agentpage_capture` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `agentpage_click` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `agentpage_close` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `agentpage_open_trap` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `agentpage_outside` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `agentpage_read` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `agentpage_view` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `backup_restore_close` : « Restaurer une sauvegarde » (ESC-78) : la lecture d’un fichier du poste lâchée
- `backup_restore_open` : « Restaurer une sauvegarde » (ESC-78) : un fichier du poste ouvert avec sa phrase de passe, qui ne quitte pas le poste
- `backup_restore_read` : « Restaurer une sauvegarde » (ESC-78) : le bloc suivant de l’archive, déchiffré sur le poste, vide à la fin prouvée
- `backup_seal_finish` : la sauvegarde d’un serveur (ESC-35) : son fichier sur le poste, gardé ou retiré
- `backup_seal_open` : la sauvegarde d’un serveur (ESC-35) : un fichier du poste, chiffré sous une phrase de passe tapée sur le poste
- `backup_seal_write` : la sauvegarde d’un serveur (ESC-35) : les octets de l’archive, chiffrés dans le fichier du poste
- `backup_unseal` : « Ouvrir une sauvegarde… » (ESC-35) : un fichier du poste ouvert en `tar.gz` sur le poste
- `browser_drive_state` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `conversation_end` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `conversation_hold` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `conversation_listen` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `conversation_say` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `conversation_start` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `conversation_stop` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `deep_links_take` : la fenêtre du poste : ses liens, son état, sa fin
- `devpage_close` : les pages des lancements, des WebViews du poste (le port du serveur de test sera relayé en mode serveur)
- `devpage_consents` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `devpage_devtools` : les pages des lancements, des WebViews du poste (le port du serveur de test sera relayé en mode serveur)
- `devpage_dismiss` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `devpage_go` : les pages des lancements, des WebViews du poste (le port du serveur de test sera relayé en mode serveur)
- `devpage_looking` : les navigateurs et les pages des agents, des WebViews du poste (ESC-669 à ESC-685)
- `devpage_mode` : les pages des lancements, des WebViews du poste (le port du serveur de test sera relayé en mode serveur)
- `devpage_open` : les pages des lancements, des WebViews du poste (le port du serveur de test sera relayé en mode serveur)
- `devpage_place` : les pages des lancements, des WebViews du poste (le port du serveur de test sera relayé en mode serveur)
- `local_voice_get` : ce qui change de machine, côté poste (ESC-538) : les fichiers reçus du serveur, ses ports relayés, ses notifications montrées, les réglages de la voix
- `local_voice_set` : ce qui change de machine, côté poste (ESC-538) : les fichiers reçus du serveur, ses ports relayés, ses notifications montrées, les réglages de la voix
- `open_url` : la fenêtre du poste : ses liens, son état, sa fin
- `overseer_hotkey_press` : le raccourci global du poste
- `overseer_shortcut_set` : le raccourci global du poste
- `overseer_voice_start` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `play_chime` : la fenêtre du poste : ses liens, son état, sa fin
- `quit_app` : la fenêtre du poste : ses liens, son état, sa fin
- `received_save` : ce qui change de machine, côté poste (ESC-538) : les fichiers reçus du serveur, ses ports relayés, ses notifications montrées, les réglages de la voix
- `received_show` : ce qui change de machine, côté poste (ESC-538) : les fichiers reçus du serveur, ses ports relayés, ses notifications montrées, les réglages de la voix
- `redraw_window` : la fenêtre du poste, dessinée de nouveau (macOS seulement)
- `restart_for_restore` : la fenêtre du poste : ses liens, son état, sa fin
- `save_image` : un dialogue du poste : le client enregistre l’image lui-même
- `server_alert` : ce qui change de machine, côté poste (ESC-538) : les fichiers reçus du serveur, ses ports relayés, ses notifications montrées, les réglages de la voix
- `server_forget` : les serveurs que connaît ce poste, leur porte et leur clé (ESC-537, EX-6) : toujours ceux du poste, quel que soit le cœur de la fenêtre
- `server_leave` : les serveurs que connaît ce poste, leur porte et leur clé (ESC-537, EX-6) : toujours ceux du poste, quel que soit le cœur de la fenêtre
- `server_link` : les serveurs que connaît ce poste, leur porte et leur clé (ESC-537, EX-6) : toujours ceux du poste, quel que soit le cœur de la fenêtre
- `server_links` : les espaces (ESC-539) : le lien de chaque serveur connu, pour les connexions de l'aiguillage et de « Partout »
- `server_note` : les serveurs que connaît ce poste, leur porte et leur clé (ESC-537, EX-6) : toujours ceux du poste, quel que soit le cœur de la fenêtre
- `server_open` : les serveurs que connaît ce poste, leur porte et leur clé (ESC-537, EX-6) : toujours ceux du poste, quel que soit le cœur de la fenêtre
- `server_relay` : ce qui change de machine, côté poste (ESC-538) : les fichiers reçus du serveur, ses ports relayés, ses notifications montrées, les réglages de la voix
- `server_rename` : les serveurs que connaît ce poste, leur porte et leur clé (ESC-537, EX-6) : toujours ceux du poste, quel que soit le cœur de la fenêtre
- `server_retry` : les serveurs que connaît ce poste, leur porte et leur clé (ESC-537, EX-6) : toujours ceux du poste, quel que soit le cœur de la fenêtre
- `server_rotate_certificate` : « Renouveler le certificat » (ESC-875) : ce poste demande à un serveur d’exécution joint en https de changer son certificat propre, puis suit la nouvelle empreinte épinglée : toujours depuis le poste
- `server_update_ask` : « Mettre à jour le serveur » (ESC-702) : ce poste, refusé pour sa version, demande au serveur de se mettre à la sienne, par son jeton
- `servers_claim` : « Prendre le serveur » (ESC-874) : ce poste prend un serveur d’exécution neuf par sa clé inscrite ou le code de son journal, son certificat prouvé d’abord : toujours depuis le poste, quel que soit le cœur de la fenêtre
- `servers_claim_lines` : « Prendre le serveur » (ESC-874) : les deux lignes qui inscrivent ce poste dans la configuration d’un serveur neuf (`ESCOUADE_OWNER`, `ESCOUADE_CLAIM_KEY`) : toujours celles du poste
- `servers_claim_team` : « Prendre le serveur » d’un serveur d’équipe neuf (ESC-861) : ce poste en devient le propriétaire par la même clé inscrite que pour l’exécution, ou par le code de son journal ; le MAC de `ESCOUADE_CLAIM_KEY` vérifié avant d’épingler, la clé de l’appareil gardée dans le trousseau des équipes, aucun secret dans la réponse : toujours depuis le poste
- `servers_coolify_forget` : « Oublier le jeton » (ESC-878) : le jeton de l’API de Coolify sort du trousseau de ce poste : toujours depuis le poste
- `servers_install` : « Installer un serveur » (ESC-878) : ce poste déploie un serveur d’équipe ou d’exécution sur le Coolify de l’utilisateur par son API, s’y inscrit, suit le déploiement puis prend le serveur ; le jeton va au trousseau : toujours depuis le poste
- `servers_install_close` : « Installer un serveur » (ESC-878) : ne plus suivre l’installation, ou en fermer le résultat ; ce qui est sur Coolify y reste : toujours depuis le poste
- `servers_install_state` : « Installer un serveur » (ESC-878) : les étapes de l’installation, l’adresse de Coolify et le projet retenus, si un jeton est gardé (jamais le jeton) : toujours depuis le poste
- `servers_pair` : « Ajouter un serveur » par https (ESC-875) : un autre poste se fait admettre par le code du propriétaire, sa clé inscrite sur le serveur, le certificat prouvé d’abord : toujours depuis le poste
- `servers_prove_again` : « Prouver à nouveau » un serveur quand le fichier des empreintes de ce poste ne se lit plus (ESC-909), jamais à distance
- `servers_recognize` : « Ajouter un serveur » (ESC-873) : ce poste reconnaît la sorte d’une adresse, sans rien de secret : toujours depuis le poste, quel que soit le cœur de la fenêtre
- `servers_view` : les serveurs que connaît ce poste, leur porte et leur clé (ESC-537, EX-6) : toujours ceux du poste, quel que soit le cœur de la fenêtre
- `set_held` : la fenêtre du poste : ses liens, son état, sa fin
- `set_unsaved` : la fenêtre du poste : ses liens, son état, sa fin
- `space_notify` : les espaces (ESC-539) : la notification d’un autre serveur, nommée par son espace, rendue par ce poste
- `space_window` : les espaces (ESC-539) : un espace dans sa propre fenêtre, une au plus
- `speech_delete` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `speech_download` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `speech_download_cancel` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `speech_info` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `speech_preview` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `speech_preview_online` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `team_account_join` : le nouvel appareil entre dans le compte par le code de l’autre (MT-8), du bureau seul comme l’admission (ESC-909)
- `team_account_pair_admit` : l’admission d’un appareil du compte dans toutes ses équipes (MT-8) : ses six mots se comparent avec son écran, jamais à distance
- `team_account_pair_cancel` : la fenêtre du code fermée : l’appareil pas encore admis sort du compte (ESC-909), jamais à distance
- `team_account_pair_refuse` : « Les mots diffèrent » : rien n’entre, l’appareil sort du compte (MT-8, ESC-909), jamais à distance
- `team_account_pair_start` : « Ajouter un appareil à mon compte » (MT-8) : le code qui ouvre le compte à un appareil, jamais à distance (ESC-909)
- `team_account_pair_step` : les étapes de ce code, jusqu’aux six mots à comparer, jamais à distance (ESC-909)
- `team_account_remove_device` : retirer un appareil du compte de toutes ses équipes (MT-8), un geste comme l’admission, jamais à distance
- `team_admit` : l’admission d’un appareil dans une équipe (SR2-08) : ses six mots se comparent avec l’écran de l’invité, jamais à distance
- `team_code` : le code d’équipe tel que cet appareil l’a lu (MT-5), qu’un administrateur seul copie, jamais à distance
- `team_code_change` : « Nouveau code », « Désactiver », son expiration et son rôle d’arrivée, « Vérifier chaque arrivée » (MT-5), des gestes d’administrateur, jamais à distance
- `team_delete` : « Effacer l’équipe » de son serveur, son nom tapé (MT-4), un geste d’administrateur sans retour, jamais à distance
- `team_leave` : « Quitter l’équipe » avec tous les appareils du compte (MT-4), jamais à distance
- `team_machine_remove` : retirer une machine de l’équipe (OE-1), un geste d’administrateur comme l’admission, jamais à distance
- `team_member_remove` : « Retirer » quelqu’un de l’équipe, et remplacer son code (ESC-910), un geste d’administrateur, jamais à distance
- `team_new_recovery` : une nouvelle clé de secours : ses 24 mots ne se montrent que sur le poste (ESC-909)
- `team_recover` : reprendre une équipe par ses 24 mots, tapés sur le poste seul (ESC-909), avec le choix de qui part, fait sur l’état montré (ESC-908)
- `team_recover_asked` : une récupération accordée : les 24 mots et les six mots de l’équipe la rendent sur ce poste (MT-10), tapés sur le poste seul (ESC-909)
- `team_recover_look` : l’état qu’une récupération ramènerait (sa date, ses membres, leurs appareils), sans rien écrire (ESC-908)
- `team_recover_look_asked` : l’état que ramènerait une récupération accordée, sans rien écrire (ESC-908)
- `team_recoveries` : les récupérations demandées par cet appareil et leur réponse (MT-10)
- `team_recovery_ask` : « Récupérer une équipe » (MT-10) : demandée à qui tient le serveur ; le jeton tiré ici, seule son empreinte envoyée
- `team_recovery_forget` : une demande de récupération retirée de cet appareil (MT-10)
- `team_request_admit` : « Faire entrer » qui demande par le code d’équipe (MT-6), un geste d’administrateur, jamais à distance
- `team_request_refuse` : « Refuser », « Refuser et bloquer ce compte » (MT-6), jamais à distance ; un téléphone refuse depuis « À toi » (`inbox_view_act`), sans voir les trois suites de six mots
- `team_requests_refuse_old` : « Refuser toutes celles de l’ancien code » (MT-6), jamais à distance
- `team_server_backup` : « Sauvegarder » un serveur d’équipe dans un fichier de ce poste, au propriétaire seul (MT-10)
- `team_server_manage` : « Gérer le serveur » (MT-10, ESC-869) : sa politique, ses équipes, ses rôles, ce qui attend, son déploiement ; au propriétaire et aux opérateurs, par le compte de ce poste
- `team_server_policy` : la politique et les quotas du serveur d’équipe (MT-10)
- `team_server_reprove` : le nouveau certificat d’un serveur d’équipe réinstallé, prouvé par l’empreinte de son journal (MT-10)
- `team_server_restore` : « Restaurer une sauvegarde » sur un serveur d’équipe neuf, au propriétaire seul (MT-10)
- `team_server_role` : un opérateur ou un compte qui crée des équipes, nommé ou retiré (MT-10)
- `team_server_rotate` : « Renouveler le certificat » d’un serveur d’équipe (MT-10)
- `team_server_settle` : une récupération ou une entrée bloquante, accordée ou refusée (MT-10)
- `team_server_team` : une équipe du serveur suspendue, rétablie, bornée ou effacée (MT-10)
- `team_server_transfer` : où en est la sauvegarde ou la restauration (MT-10)
- `team_server_update` : si une version du serveur d’équipe est sortie, et comment il la prend (MT-10)
- `team_server_update_to` : « Mettre à jour » un serveur d’équipe (MT-10)
- `team_servers_managed` : les serveurs d’équipe que le compte de ce poste gère, et ce qui y attend (MT-10)
- `team_set_role` : changer le rôle d’un membre de l’équipe (TU-2), un geste d’administrateur comme l’admission, jamais à distance
- `update_check` : l’updater du client : le client et le serveur ont chacun le leur
- `update_close` : l’updater du client : le client et le serveur ont chacun le leur
- `update_download` : l’updater du client : le client et le serveur ont chacun le leur
- `update_postpone` : l’updater du client : le client et le serveur ont chacun le leur
- `update_presence` : l’updater du client : le client et le serveur ont chacun le leur
- `update_restart` : l’updater du client : le client et le serveur ont chacun le leur
- `voice_cancel` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_delete_model` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_download` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_download_cancel` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_info` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_meter_set` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_meter_start` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_meter_stop` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_mistral_key` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_online_catalog` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_online_key_delete` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_online_key_set` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_online_keys` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_start` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `voice_stop` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste

#### Changent de machine, servies

Elles changent de machine en mode serveur (table « Ce qui change de machine »), mais marchent telles quelles : servies.

- `account_login` : la connexion d’un compte dans un terminal : sa sortie va au client, le navigateur s’ouvre sur la machine du cœur (à essayer harness par harness)
- `attach_cancel` : les fichiers joints : une copie envoyée en morceaux d’octets bruts (trames binaires, ESC-495), écrite sur la machine du cœur
- `attach_chunk` : les fichiers joints : une copie envoyée en morceaux d’octets bruts (trames binaires, ESC-495), écrite sur la machine du cœur
- `attach_discard` : les fichiers joints : une copie envoyée en morceaux d’octets bruts (trames binaires, ESC-495), écrite sur la machine du cœur
- `attach_finish` : les fichiers joints : une copie envoyée en morceaux d’octets bruts (trames binaires, ESC-495), écrite sur la machine du cœur
- `attach_open` : les fichiers joints : une copie envoyée en morceaux d’octets bruts (trames binaires, ESC-495), écrite sur la machine du cœur
- `check_authorities` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `claude_locate` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `conversation_send` : le micro, les haut-parleurs et leurs modèles : la voix tourne sur le poste
- `create_project` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `demo_create` : le projet de démonstration, écrit dans le dossier de données de la machine du cœur
- `demo_remove` : le projet de démonstration, écrit dans le dossier de données de la machine du cœur
- `first_commit` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `folder_project` · téléphone : « Un dossier du serveur › Créer le projet ici » du téléphone (MO-10) : un dossier de la machine du cœur fait projet, plus étroit que `create_project`
- `inspect_folder` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `inspect_setup` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `onboarding_clone` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `onboarding_folder` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `paste_image` : l’image collée, envoyée en données par le client
- `plugin_inspect_dev` : un chemin de la machine du cœur : il marche tel quel ; le navigateur, et la fenêtre sur un serveur, ne le demandent pas (« Charger un dossier… » y est refusé et dit, BC-4)
- `plugin_inspect_folder` : un chemin de la machine du cœur : il marche tel quel ; le navigateur, et la fenêtre sur un serveur, le choisissent parmi les dossiers du serveur (`fs_browse`, BC-4)
- `shared_preview` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `suggest_run_commands_at` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `suggest_worktree_steps_at` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `team_plugin_key_create` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `team_plugin_key_import` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `team_plugin_submit` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `team_project_clone` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)
- `team_project_logo` : un chemin de la machine du cœur : il marche tel quel (le navigateur des dossiers du serveur viendra avec le mode serveur)

#### Changent de machine, refusées

Elles ne marchent pas encore telles quelles : refusées avec l'erreur `not-served-yet`, pour le ticket du mode serveur.

- `agent_local_open` : ouvert sur la machine du cœur : téléchargé sur le poste en mode serveur
- `agentpage_close_row` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `agentpage_drop_proposal` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `agentpage_info` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `agentpage_open_template` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `agentpage_place` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `agentpage_reopen` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `agentpage_rows` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `agentpage_version` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `attach_origin` : l’origine d’un fichier déposé sur le poste (Windows) : lue par le client et envoyée en mode serveur
- `browser_drive_hand` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `browser_drive_password` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `browser_drive_place` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `browser_drive_revisit` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `clipboard_image` : lu sur la machine du cœur : lu par le client et envoyé en mode serveur
- `devpage_consent` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `devpage_lend` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `devpage_open_answer` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `devpage_open_asks` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `devpage_revoke` : une page d’agent ou un navigateur du poste et l’état du cœur qui le pilote : à faire avec le mode serveur des navigateurs
- `file_origin` : l’origine d’un fichier déposé sur le poste (Windows) : lue par le client et envoyée en mode serveur
- `fs_reveal` : ouvert sur la machine du cœur : téléchargé sur le poste en mode serveur
- `inbox_open_file` : ouvert sur la machine du cœur : téléchargé sur le poste en mode serveur (`inbox_file_bytes` le sert déjà)
- `inbox_save_file` : « Enregistrer sous… » d’un fichier de la boîte (ESC-510) : le dialogue du système et la copie sur la machine du cœur : téléchargé sur le poste et enregistré par le client en mode serveur (`inbox_file_bytes` le sert déjà)
- `lsp_log` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `lsp_release` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `lsp_release_view` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `lsp_restart` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `lsp_running` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `lsp_send` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `lsp_servers` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `lsp_start` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `lsp_trust` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `lsp_trust_worktree` : les serveurs de langage de l’éditeur : leurs messages à la fenêtre deviendront des événements
- `open_path` : ouvert sur la machine du cœur : téléchargé sur le poste en mode serveur
- `read_logo` : lu sur la machine du cœur : lu par le client et envoyé en mode serveur
- `sent_file_open` : ouvert sur la machine du cœur : téléchargé sur le poste en mode serveur
- `set_project_logo` : lu sur la machine du cœur : lu par le client et envoyé en mode serveur

### Les portées des appareils (ESC-570, SR1-01)

Avant MO-4, tout appareil appairé avait toute la fenêtre : le terminal, les fichiers, les secrets, l'appairage, la révocation, l'exposition au réseau. Un téléphone perdu ou une page piégée dans la WebView valait un poste. Chaque appareil a maintenant une **portée**, choisie à l'appairage et gardée dans `remote-devices.json` (`scope`) :

- **`computer`** (« Poste ») : tout ce qui est servi, comme avant. Un appareil d'avant les portées en est un (le champ absent). Né de « Créer un code », de `escouade-server pair` ou de « Se connecter à un serveur ».
- **`phone`** (« Téléphone ») : ce que fait l'app du téléphone, rien d'autre : la boîte « À toi », répondre aux autorisations et aux questions, lire et écrire dans une conversation, les fichiers d'une demande et d'une conversation, ce qui attend d'un coup d'œil, le Kanban en gestes simples (lancer, valider, renvoyer, « L'agent résout », un ticket créé). Ni terminal, ni fichiers, ni secrets, ni plugins, ni appareils, ni réglages réseau. Né du QR code d'un téléphone, et toujours d'un appairage par le tunnel du téléphone ou avec une clé de téléphone (`Pair.key`), quel que soit le code.

**Chaque commande a sa portée** : dans `remoteapi/list.rs`, chaque groupe la dit (`served(phone) { … }`, `served(computer) { … }`, `desk(computer) { … }`…) ; la macro refuse un groupe sans portée, et une commande refusée à distance (`desk`, `moves_refused`) est d'un poste. Dans la liste ci-dessus, une commande qu'un téléphone peut appeler est suivie de « · téléphone » ; `remoteapi_tests` vérifie que cette section et la liste disent la même portée, et que les commandes d'un téléphone sont exactement celles qu'il nomme (une de plus se décide, elle ne s'ajoute pas par mégarde).

**Vérifiée avant la classe** : `dispatch` (`remoteapi/server.rs`) compare la portée de l'appareil de la connexion à celle de la commande avant toute autre chose ; refusée, la commande ne s'exécute pas et le client reçoit l'erreur nommée `scope`. Les commandes « appareils » (`remote_pair_code`, `phone_pair_qr`, `remote_devices`, `remote_device_revoke`, `phone_*`) sont d'un poste, et `remote_pair_code`, `phone_pair_qr` et `remote_device_revoke` le vérifient encore elles-mêmes (la fenêtre, ou un appareil `computer`).

**Le jeton d'un téléphone n'est jamais envoyé** (SR1-15) : à l'appairage, le natif du téléphone fait une paire de clés X25519 et en donne la moitié publique avec le code (`{ t: 'pair', code, name, key }`) ; le cœur répond la moitié publique d'une paire à lui (`paired.key`, `token` vide), et chacun dérive du secret partagé, par HKDF-SHA256 (sans sel), le jeton de l'appareil (`escouade-mobile/device-token/v1`) et la clé de l'appairage (`escouade-mobile/pairing-key/v1`, qui scellera les notifications, MO-6, gardée au trousseau du cœur sous `remote-device-key-<id>`). Le proxy local du téléphone écrit le jeton dans l'en-tête `X-Escouade-Device` de chaque requête ; le JavaScript de la WebView donne un jeton vide dans sa poignée de main. Un même vecteur de test (le téléphone [1; 32], le cœur [2; 32]) est vérifié par la crate, par le cœur et par le côté navigateur du plugin.

### Le protocole et ses versions (ESC-834, 2026-12-08)

Avant ESC-834, la poignée de main exigeait la même version d'Escouade des deux côtés : chaque mise à jour du poste, même une bêta, refusait le téléphone (« Le serveur est en 2.3.0-beta.13, ce client en 2.3.0-beta.11 ») jusqu'à la sortie d'une nouvelle app. Un client et un serveur vont maintenant ensemble par le **numéro de protocole** de l'API distante, jamais par leur version d'Escouade, qui ne sert plus qu'à l'affichage.

**Les numéros** (`remoteapi/proto.rs`) : `PROTOCOL`, le protocole que parle ce build ; `MIN_CLIENT_PROTOCOL`, le plus ancien client que le serveur sert encore ; `MIN_SERVER_PROTOCOL`, le plus ancien serveur auquel un client de ce build parle encore. Les clients disent les mêmes : `src/lib/protocol.ts` (la fenêtre sur un serveur, la page du navigateur, la PWA `/m/`, l'app du téléphone) et `crates/escouade-mobile/src/car/conn.rs` (le mode voiture, natif) ; `remoteapi_protocol_tests` vérifie qu'ils suivent.

**La règle** (`proto::verdict`) :

- Le client dit `protocol` et `minProtocol` dans `hello` (ou `prove`), à côté de sa `version`. Le serveur le prend quand les deux plages se rencontrent : son protocole au moins `MIN_CLIENT_PROTOCOL`, et son `minProtocol` au plus le protocole du serveur. Sinon `refused` (`version`), avant toute commande, avec le côté à mettre à jour : le client si son protocole est trop ancien, le serveur si le plus ancien qu'il parle est plus récent que celui du serveur.
- Le serveur ne cherche sa mise à jour (ESC-702) et ne dit comment le mettre à niveau (`serverUpdate`, ESC-515) que dans ce dernier cas : un client vraiment plus récent par son protocole.
- Un client d'avant les protocoles (les apps mobiles déjà installées, les postes d'avant ESC-834), qui n'en dit aucun, garde la règle d'avant et rien de plus : pris à la même version exacte, refusé sinon, « mettre à jour le client ».
- Le `welcome` dit le protocole du serveur (`protocol`, `minProtocol`) et les commandes qu'il sert à cette connexion (`served` : celles de la liste servies à distance, dans la portée de l'appareil). Un client refuse lui aussi un serveur trop ancien pour lui (`client_verdict`, `serverTooOld` côté TypeScript : « mettre à jour le serveur »). Un serveur d'avant n'en dit rien : il a pris le client à sa version, tout est servi.
- Le refus du jeton dit aussi les protocoles du serveur avec sa version, pour l'étape « Connexion » d'un poste pas encore appairé (`servers::paired_with`).
- Les versions affichées se comparent avec leur pré-version (`proto::compare_versions`, semver : `2.3.0-beta.11 < 2.3.0-beta.13 < 2.3.0`) ; `to_update` ne dit plus « le serveur » quand c'est le client qui a une bêta de retard.

**La sécurité ne change pas** : le jeton (ou la preuve du navigateur) et le tunnel passent d'abord, comme avant ; le protocole n'est lu que d'un appareil reconnu par son propre chemin, n'ouvre aucune commande ni aucun chemin d'authentification, et la portée reste vérifiée à chaque appel. Un protocole hors plage est refusé à la poignée de main, avant toute commande.

**Ce qui ne sert pas, se cache** : la fenêtre lit `served` (`connection.served`, `serves(conn, cmd)`) ; un appel d'une commande non servie est répondu sur place (`not-served`, « « X » n'est pas servi à distance par ce serveur »), jamais envoyé. L'app du téléphone cache « Nouveau projet », « Nouvel agent », « Nouveau ticket » et le mode voiture d'un espace qui ne sert pas `clone_start` et `fs_browse`, `agent_launch`, `ticket_create`, `device_car_state`.

**Quand monter le numéro** :

- **Un changement qui ajoute** ne le change pas : une commande, un argument optionnel (`Option`), un champ de résultat, un champ optionnel d'un message, un message, un événement. Le client cache ce que le serveur ne sert pas.
- **Un changement qui casse** le monte : une commande, un argument, un champ ou un message retiré, renommé ou d'un autre type ; un argument obligatoire de plus ; une commande qui passe d'un téléphone à un poste seul. Monter aussi `MIN_CLIENT_PROTOCOL` quand le serveur ne sert plus l'ancien (sinon il continue de le servir, et le code garde les deux), et `MIN_SERVER_PROTOCOL` quand le client ne sait plus parler à l'ancien serveur.

**Le garde-fou** : `src-tauri/src/remoteapi/protocol-shape.txt` fige la forme du protocole, lue dans les sources par `remoteapi_protocol_tests` (syn) : une ligne par commande (portée, classe, et pour une servie l'empreinte de ses arguments, de son résultat et des types qu'ils portent, suivis jusqu'à leur définition, attributs `serde` compris ; seulement les types sérialisés (ESC-853), trouvés par leur chemin (ESC-881) : le chemin écrit, sinon le module qui les cite, sinon son `use`, avec le nom seul en repli, jamais l'homonyme d'un autre module), par variante de `ToServer` et de `ToClient`, pour les trames binaires, les codes des refus et les événements (ceux de `subscribe` par son canal, ceux de l'hôte). Le test échoue dès qu'elle change, jusqu'à ce que :

- le changement soit dit additif, avec sa note : `ESCOUADE_PROTOCOL_SHAPE="additive:ESC-123 : la commande foo" cargo nextest run -p escouade --lib -E 'test(the_shape_of_the_protocol)'` (refusé si une commande ou un message disparaît, ou si une commande se restreint) ;
- ou le numéro monte (`proto.rs`, `protocol.ts`, la voiture), puis `ESCOUADE_PROTOCOL_SHAPE=bump` (refusé tant que le numéro n'a pas monté ; les notes du numéro d'avant partent).

**Pour les e2e** : `ESCOUADE_SERVER_TEST_PROTOCOL` (build de debug seul) donne à `escouade-server` d'autres protocoles, `N` ou `MIN-N` : `0` fait un serveur d'avant les protocoles, `2-2` un serveur qui ne sert plus le protocole 1.

**Un serveur d'avant les protocoles** (avant la v2.3.0-beta.14, ESC-855) ne prend qu'un client de sa version exacte et ne dit aucun protocole dans son refus (ou `0`, celui d'un build de debug à `ESCOUADE_SERVER_TEST_PROTOCOL=0`). Le client ne le contourne pas et n'emprunte jamais sa version : il dit que c'est **le serveur à mettre à jour, une fois**, parce qu'il date d'avant la compatibilité par protocole, jamais le client, quoi que ce serveur dise dans `update` (le sien comparait les seuls trois premiers nombres). Côté TypeScript `refusedBeforeProtocols` (`src/lib/protocol.ts`), lu par le transport (`remote.error.serverBeforeProtocols`, `refusal.beforeProtocols`) et par le pairage du téléphone ; côté Rust `servers::before_protocols`, `Problem::Version { before_protocols }` et `paired_with`. L'espace du serveur le dit (`servers.problem.version.beforeProtocols`) et offre « Mettre à jour le serveur ».

### Un client plus récent sur un serveur plus ancien (ESC-855, 2026-12-11)

**L'inventaire de ce qui s'est ajouté depuis le premier serveur de chaque protocole servi.** Les empreintes de `protocol-shape.txt` d'avant ESC-850, ESC-853 et ESC-881 suivaient aussi des types jamais sérialisés, ou des homonymes d'autres modules : les comparer d'une étiquette à l'autre ne dit rien. Le test ignoré `what_the_protocol_added_since` lit la forme des sources d'une étiquette avec les règles d'aujourd'hui, et dit chaque commande, message ou événement nouveau ou changé, avec les définitions qui diffèrent :

```
mkdir <dossier> && git archive v2.3.0-beta.14 src-tauri/src crates | tar -x -C <dossier>
ESCOUADE_PROTOCOL_SINCE=<dossier> cargo nextest run -p escouade --lib --run-ignored only --no-capture \
  -E 'test(what_the_protocol_added_since)'
```

Fait au 2026-12-11 depuis la v2.3.0-beta.14 (le plus ancien serveur permis) et la v2.3.0-beta.15 (la dernière du protocole 1) : deux commandes nouvelles (`search_spec_docs`, `ticket_spec`), les autres changements sont des champs facultatifs ou ce que le protocole 2 a retiré. Chaque ajout et ce que le client en fait :

| Ajout | Depuis | Absent chez un serveur plus ancien |
| --- | --- | --- |
| `car_agents` : `color`, `letters`, `ticket`, `title` (ESC-836) | beta.15 | Défaut : la voiture garde le nom et les initiales (`car::parse_agents`, testé par « A computer from before ESC-836 says no face ») ; Android Auto aussi (`CarContacts.kt`) |
| `search_spec_docs` (Ctrl K, ESC-845) | beta.16 | Répondu sur place (`not-served`) ; `ConvSearch` garde les conversations seules |
| `ticket_spec` (« Ce qui change », ESC-846) | beta.16 | **Corrigé ici** : la colonne de la spec disait « Diff de la spec non lu : « ticket_spec » n'est pas servi… » ; elle se cache, rien n'est demandé (`WhatChanges.test.ts`) |
| `restored.foundAgain` (bêta 17) | beta.17 | Facultatif, lu comme absent (`RecoveryBanner`) |
| `features.docs` devenu facultatif, `settings.featuresUsed` lu avec indulgence (ESC-847) | beta.16 | Un ancien serveur dit encore `docs` : la fenêtre ne montre plus les Docs (`ShownFeature`), le champ est ignoré |
| `beforeProtocols` sur le problème de version d'un serveur (ESC-855) | ici | La vue d'un poste sur ses serveurs, jamais lue d'un serveur ; noté additif dans `protocol-shape.txt` |
| `ToClient::Refused`, `HostEvent` | — | Empreintes changées par ESC-850 et ESC-853 seulement, rien sur le fil |
| Les commandes des Docs retirées (ESC-848) | protocole 2 | Le client d'aujourd'hui ne les appelle plus |
| Le code d’un appareil du compte et la clé de secours, du bureau seul (ESC-909) | protocole 3 | Une fenêtre les fait chez elle, comme les autres commandes du bureau ; celle d’avant qui les demande au serveur est refusée par leur nom |
| Ce qu'un serveur du protocole 1 envoie encore des Docs : `discussion` d'un agent, `Feature::Docs`, les signaux `documents` et `specEdits`, les événements `docsShare` et `docsCompared`, les champs des Docs du manifeste et de `TeamDocsView` | protocole 1 | Ignoré : aucun écouteur, des champs en trop (le job de compatibilité le vérifie : aucune erreur dans la page) |
| Le refus d'un serveur d'avant les protocoles, dans la voiture | ici | **Corrigé ici** : `car::conn::refusal` dit de mettre le serveur à jour, plus le texte de l'ancien serveur |

Les messages de la poignée de main et le refus d'un serveur d'avant les protocoles : **corrigés ici** (ci-dessus), le texte de `servers.problem.version.text` aussi (« Il faut la même version des deux côtés », faux depuis ESC-834).

**Le job de compatibilité** : « Compatibility with released servers (escouade-server) » (`ci.yml`, `compat-servers`, Linux), à part de celui du serveur d'équipe (ESC-856). Pour chaque version de `tests/compat/servers.json` :

1. `node scripts/compat-server.mjs <version> <dossier>` télécharge `escouade-server-<version>-linux-x64.tar.gz` de la release GitHub, vérifie sa SHA-256 (`.sha256`) et sa signature (`.sig`, la clé de l'updater de `tauri.conf.json`, par `scripts/minisign-verify.mjs`, comme `escouade-server update`) **avant** de rien extraire, puis dit le chemin du programme. Une archive déjà là est vérifiée de nouveau.
2. `playwright.compat.config.ts` (`tests/compat/released-server.spec.ts`, Chromium) lance ce binaire publié par le harnais du client navigateur (`tests/browser/harness.ts`) ; avec `ESCOUADE_E2E_PAGE=dist-web`, la redirection locale sert **la page du commit** (le même code que la fenêtre sur un serveur, marquée servie) et ne relaie au serveur que la WebSocket de l'API : la page d'aujourd'hui sur l'API d'hier. Le client de l'API du test dit ses protocoles.
3. Le test : appairé par un code, un projet d'un dossier du serveur, un agent du faux `claude` et sa réponse, Ctrl K, un ticket sur le Kanban, un terminal. Aucun appel d'une commande absente de `served` n'est envoyé, aucun ne revient refusé (`unknown-command`, `not-served-yet`, `desk-only`), aucune erreur dans la page. Le rapport dit ce que ce serveur ne sert pas de la forme d'aujourd'hui (au 2026-12-11 : `search_spec_docs, ticket_spec` pour les beta.14 et 15, rien pour la beta.18).

Le binaire publié ne lit aucun crochet de debug (`ESCOUADE_SERVER_TEST_*`), et n'en a pas besoin : le faux `claude` passe par `claudePath` des réglages et le plugin Claude Code vient de l'amorce de l'archive (`seed/`). Rien n'est construit depuis une étiquette.

**Ajouter une version** : changer `tests/compat/servers.json`. Une nouvelle version publiée du dernier protocole remplace la sienne ; un protocole monté ajoute sa ligne quand sa première version est publiée ; `MIN_SERVER_PROTOCOL` monté retire les lignes du dessous et marque `oldest` la première version publiée du nouveau minimum. `scripts/compat-server.test.ts` vérifie la liste (un `oldest` au `MIN_SERVER_PROTOCOL`, une ligne par protocole d'avant celui d'aujourd'hui, le protocole que dit l'étiquette de chaque version quand les étiquettes sont là) et la vérification d'une archive (bonne, altérée, signée d'une autre clé).

**Le lancer en local** (Linux, ou WSL : voir le souvenir de l'e2e du client navigateur pour Chromium sans `sudo`) :

```
npx vite build -c vite.web.config.ts
bin=$(node scripts/compat-server.mjs 2.3.0-beta.14 ~/compat/2.3.0-beta.14)
ESCOUADE_E2E_SERVER=$bin ESCOUADE_E2E_PAGE=dist-web ESCOUADE_COMPAT_VERSION=2.3.0-beta.14 ESCOUADE_PORT_BASE=<base> \
  npx playwright test -c playwright.compat.config.ts
```

## Le mode serveur

### Ce que voit l'utilisateur

- **Sur le VPS.**
  - `escouade-server` : Linux x64 et arm64, sans WebKit ni GTK.
  - Une commande d'installation pose un service systemd : de l'utilisateur avec `loginctl enable-linger`, ou du système.
  - Les données vont dans `~/.escouade`, comme aujourd'hui.
  - `escouade-server pair` affiche un code d'appairage pour un nouvel appareil.
- **Sur le PC.**
  - Réglages › Serveurs › « Ajouter un serveur » : l'adresse https du serveur, puis sa prise ou le code d'appairage la première fois (EX-2, EX-3). Depuis EX-6, plus de SSH pour joindre ou installer un serveur.
  - La barre de titre dit sur quelle machine on est. On repasse en local d'un clic.
- **H24.** Fermer le client, éteindre le PC ou couper le réseau ne touche à aucun agent : ils tournent sur le serveur, et le client n'en est qu'une vue.

### La connexion : l'adresse https (EX-6)

- **Avant EX-6.** Le client lançait le `ssh` du système (`ssh -N -L <port local>:127.0.0.1:<port du serveur> <hôte>`), avec la config, l'agent et les `known_hosts` de l'utilisateur. Retiré par ESC-876 (§ « Le retrait de SSH, EX-6 »).
- **Depuis.** Le cœur du poste ouvre une porte sur sa boucle locale (`servers::https`), qui joint le serveur en wss par son adresse https et prouve ce poste par un défi signé (EX-3). Un serveur de test ou le retour d'une connexion de compte sur `localhost` ne se relaient pas encore jusqu'au poste.
- **Plus tard.** WireGuard intégré (celui du téléphone, plus bas) et Tailscale s'il est installé, pour un téléphone.

### Ce qui change de machine

La dernière colonne dit ce que fait le client depuis MS-4 (ESC-538, « Ce qui change de machine, MS-4 » plus bas).

| Quoi | Aujourd'hui | En mode serveur | Côté client (ESC-538) |
| --- | --- | --- | --- |
| Choisir un dossier (assistant « Nouveau projet ») | Sélecteur du système | Un navigateur des dossiers du serveur, servi par le cœur ; cloner un dépôt devient le cas courant | Fait : « Cloner un dépôt » d'abord, « Un dossier du serveur » (`fs_browse`, `clone_repo`) |
| Logo d'un projet | Chemin d'une image | L'image envoyée au serveur | Fait : lue sur le poste, ses octets envoyés (`set_project_logo_bytes`) |
| Fichiers joints | Chemin d'origine (Windows) ou copie | Toujours une copie envoyée | Fait : toujours une copie (corps bruts, ESC-495) |
| Coller une image | Presse-papiers lu par le cœur sous Linux | Lu par le client, envoyé | Fait : `clipboard_image` du poste, puis l'envoi d'une image collée |
| Fichiers envoyés par un agent | « Ouvrir » et « Afficher dans le dossier » sur la machine du cœur | Téléchargés sur le poste ; « Ouvrir » ouvre la copie (jamais un exécutable, comme ESC-171) ; « Afficher » les montre dans le panneau Fichiers | Fait (S12) : `sent_file_bytes`, `agent_local_bytes`, puis `received_save` sur le poste ; « Voir sur le serveur » |
| « Afficher dans l'Explorateur » | Explorateur du système | Panneau Fichiers, ou caché | Fait : le panneau Fichiers pour un projet, caché pour les dossiers des données |
| Serveur de test d'un agent (Lancement) | 127.0.0.1 du poste | Un port local du client, relayé vers le 127.0.0.1 du serveur (WebSocket du rechargement à chaud compris) | Fait : une redirection SSH de plus par port (`server_relay`), pas dans la connexion de l'API (voir plus bas) |
| Notifications, son, clignotement, tray | Par le cœur | Un événement, rendu par le client ; le cœur ne notifie plus rien lui-même | Fait : `server_alert` sur le poste, le nom de l'espace en tête, le clic rendu au serveur (`host_notification_click`) |
| Voix (micro, Whisper, Piper, voix en ligne) | Micro et haut-parleurs de la machine du cœur | Sur le poste : le module voix tourne dans le client et envoie le texte ; la clé d'une voix en ligne reste au trousseau du poste | Fait : ses commandes étaient du poste (`desk`) ; ses réglages sont maintenant ceux du poste (`local_voice_get`, `local_voice_set`) |
| Connexion d'un compte | CLI lancé dans un PTY, navigateur ouvert sur la même machine | L'adresse de connexion s'ouvre sur le poste ; le retour par `localhost` relayé, sinon un code (S13) | Fait : la page ouverte au clic, le retour relayé sur le même port, sinon le code ; harness par harness plus bas |
| Secrets (clés de Cursor, des intégrations, des voix) | Trousseau (Windows, macOS) | Un fichier lisible du seul propriétaire, dans les données du serveur (pas de Secret Service sur un VPS), et l'interface le dit | Fait : « Gardée dans un fichier sur Travail » là où un secret se donne ; les clés de la voix restent au poste |
| Mise à jour | L'app se met à jour | Le client et le serveur, chacun le sien ; le serveur avec la même signature que l'updater ; le client propose de mettre le serveur à sa version | Fait : la mise à jour signée du serveur est d'ESC-515 (`escouade-server update`, `serverUpdate` dans le refus de version) ; le serveur se met à jour seul et le client a l'écran « Mettre à jour le serveur » (ESC-702, ci-dessous) |
| Serveur MCP | 127.0.0.1 du poste | 127.0.0.1 du serveur : les agents du serveur l'atteignent ; un Claude Code du poste qui pilote Escouade passera par le tunnel (plus tard) | Rien à faire : il marche tel quel sur le serveur ; le pilotage depuis le poste reste à faire |
| WSL | Windows | Sans objet | Fait : sur un serveur, Réglages › Avancé ne montre que bash |

### Ce qui marche tel quel

- Les agents et leurs harness, installés sur le serveur.
- Git et les worktrees.
- Le Kanban et l'autopilote.
- Les terminaux et les vues TUI : le PTY tourne sur le serveur, xterm rend sur le poste.
- L'éditeur et les recherches.
- Les comptes et les quotas.
- Le remote control de claude.ai, plus utile encore H24 : une session reste joignable depuis l'app Claude.

### Points durs

- **Les connexions sans navigateur.** Pour chaque harness, il faut voir ce que fait son retour par `localhost` quand le navigateur est sur une autre machine. C'est à essayer avant tout.
- **Les identifiants des comptes vivent sur le VPS.** Sa sécurité devient celle des comptes : disque, accès SSH, sauvegardes. À dire à l'installation.
- **Les droits des agents.**
  - Sur un VPS jetable, le mode sans permission est moins risqué que sur le PC.
  - Mais un VPS garde souvent des secrets d'hébergement (clés d'un cloud). Les fichiers privés (`fence.rs`) s'appliquent de la même façon.
- **Redémarrer le serveur coupe les tours en cours.** Une mise à jour attend la fin des tours, ou le propose.
- **Un serveur, un utilisateur.** Les comptes sont les siens. Plusieurs appareils du même utilisateur, oui ; deux personnes sur le même serveur, hors champ.
- **Un serveur sans affichage ni son.** Il faut vérifier que rien du cœur ne suppose un bureau :
  - `single-instance` passe par D-Bus, d'où un verrou par fichier à la place ;
  - cpal ;
  - GTK du presse-papiers.
- **Les tests.** Un e2e lance `escouade-server`, puis le client par une redirection locale : sans SSH réel en CI, et avec un `ssh` du système vers `localhost` en option.

### Le mode serveur, MS-1 (ESC-514, 2026-11-17) : `escouade-server`

La spec le décrit (« Escouade à distance › Le mode serveur »). Le client qui s'y connecte (« Se connecter à un serveur », le tunnel SSH), le service systemd, l'image Docker et la mise à jour signée du serveur sont d'autres tickets.

- **Le cœur sans Tauri** (`docs/CRATES.md`, § 14, et sa décision) : aucun fichier déplacé. Le crate de l'app a une feature `desktop` (par défaut) qui porte Tauri, ses plugins, GTK, WebKitGTK et le reste du bureau ; sans elle, `crates/escouade-tauri-shim` tient lieu de Tauri sous son nom (`async_runtime`, `ipc::Channel`, les corps de l'IPC, `http`, `Url`), et ce qui ne sert que la fenêtre n'est pas compilé (`#[cfg(feature = "desktop")]`). Les commandes refusées à distance par leur classe (`desk`, `moves_refused`) n'existent pas dans le serveur : sa table de l'API les refuse (`remoteapi::refused_here`).
- **Le binaire** (`src-tauri/src/bin/escouade-server.rs`, `src-tauri/src/server/`) : `cargo build -p escouade --bin escouade-server --no-default-features`. Il ne lie que la libc, libm, libgcc_s et libstdc++ (whisper.cpp et eSpeak NG, liés en statique) : ni WebKit, ni GTK, ni D-Bus, ni ALSA (le micro et les haut-parleurs, cpal, sont la feature `devices` de la voix, que seul le bureau prend), ni X11 ou Wayland. Vérifié par `scripts/server-libs.sh` (`ldd`) et par `scripts/server-trial.sh` dans un conteneur `debian:trixie-slim` nu, sans affichage : il démarre, sert l'API sur 127.0.0.1 seulement, fait un code d'appairage, refuse un second serveur sur son dossier et s'arrête à SIGTERM avec le code 0, son état écrit. Le job « Server (Linux x64 / arm64) » de la CI fait les deux (runners `ubuntu-24.04` et `ubuntu-24.04-arm`, sans WebKitGTK ni GTK installés). Sous Windows, il se construit avec `desktop` pour l'e2e. Construit sur Ubuntu 24.04, il demande la glibc 2.39 (Debian 13) : une release pour des systèmes plus anciens se construira sur une base plus ancienne.
- **Ce qu'il fait** (`server::serve`) : le verrou du dossier de données d'abord (`headless::InstanceLock` ; « Escouade tourne déjà sur ce dossier de données (…) : un seul à la fois. »), les groupes de process laissés par un arrêt brutal, le cœur sans fenêtre sur un hôte qui garde ses secrets dans un fichier (`Headless::start_locked`), l'API sur 127.0.0.1:46480 (`--port`), puis ce que l'app fait une fois son cœur levé (la migration des comptes, `claude` de WSL réchauffé, les modèles des comptes, la mise à jour de Claude Code). À SIGTERM ou SIGINT : l'API fermée, `Core::shutdown` (les tours coupés, les process et les plugins arrêtés, l'état écrit), le dossier lâché.
- **Ses commandes** : `run` (par défaut), `pair`, `devices`, `devices revoke <id>`, `--data-dir`, `--port`, `--listen <adresse>` (une autre interface que 127.0.0.1, pour Docker ou un proxy : il avertit, rien n'est ouvert par défaut), `--debug`, `--version`, `--help` (partout : `pair --help` ne fait pas de code). Elles parlent la langue des réglages du dossier, sinon celle du système.
- **L'appairage** (`remoteapi::pairing`) : `pair` écrit `remote-pairing.json` (0600, l'empreinte SHA-256 du code, sa fin), sous le verrou d'un fichier `.lock` à côté (`headless::with_file_lock` : le serveur et `pair` sont deux process) ; un code de 8 lettres sans 0, O, 1 ni I (40 bits), valable 10 minutes, une fois. **Un code faux ne finit pas le code qui attend** (ESC-654 : cinq codes faux de n'importe qui le finissaient, et bloquaient l'appairage à volonté) ; ce sont les bornes du serveur qui tiennent la force brute (« Les bornes », ci-dessus) : 20 essais par source et par minute, 120 en tout, soit au plus 1 200 codes lus pendant les 10 minutes d'un code, sur 32⁸ = 2⁴⁰ ≈ 1,1 × 10¹² : une chance sur 900 millions de tomber juste, quel que soit le nombre de sources. Le client l'envoie à la place de la poignée de main (`{"t":"pair","code","name"}`) ; le serveur répond `{"t":"paired","device","token"}` puis ferme, ou refuse (`pairing`, compté comme une poignée de main ratée de sa source). Comparé en temps constant ; ni le code ni le jeton dans le journal.
- **Les appareils entre deux process** (`remoteapi::devices`) : chaque changement de `remote-devices.json` (ajout, révocation, dernière connexion) relit le fichier sous son verrou, puis l'écrit ; le serveur le relit quand il a changé (à chaque poignée de main, et toutes les 2 s : un appareil révoqué par `escouade-server devices revoke` est déconnecté).
- **Les secrets** (`server::secrets::FileStore`) : le magasin en fichier d'ESC-499 n'est pas encore dans `release/2.3` (parti de `main`) ; ce ticket en fait un au plus simple, à réunir avec lui quand il sera reversé : `secrets.json` (0600, remis à 0600 au démarrage s'il ne l'est plus), relu quand un autre process l'a changé, écrit sous son verrou. Il garde tout ce que le cœur garde au trousseau sur un poste : les jetons des appareils, les clés des intégrations, de Cursor, des voix en ligne et des plugins. Le `welcome` porte `secretsInFile` (`Host::secrets_in_file`) ; la fenêtre le lit (`connection.secretsInFile`), l'interface qui le montre vient avec le client.
- **Le journal** (`server::logs`) : chaque ligne sur la sortie standard (systemd, Docker) et dans `server.log` du dossier de données, qui tourne à 5 Mo (trois anciens gardés). Sous Unix, le journal est en 0600 et le dossier de données en 0700 quel que soit l'`umask` (SR1-13, ESC-640 : un serveur lancé à la main, sans le `UMask=0077` de systemd ni le `/data` de l'image).
- **La fenêtre sur un autre cœur** (`remoteapi::window`, build de debug) : `ESCOUADE_REMOTE_URL` (une WebSocket de 127.0.0.1) et `ESCOUADE_REMOTE_API_TOKEN` mettent la fenêtre sur l'API d'un `escouade-server` ; le cœur de l'app ne sert alors rien, les commandes du poste restent les siennes.
- **Les essais** : Rust (`server_tests` : la ligne de commande, l'appairage et ses refus (expiré, redonné, faux, trop d'essais, un nouveau code qui remplace l'ancien), les secrets en fichier et leurs droits, le verrou d'un fichier, l'appairage par la WebSocket puis la connexion par le jeton et la révocation par un autre process, le journal sans code ni jeton, l'arrêt propre et son état écrit, le refus d'un dossier tenu) ; Vitest (`secretsInFile`) ; e2e (`server.spec.ts`, `tests/e2e/server.ts` : `escouade-server` sur un dossier neuf, `pair`, une redirection locale en Node à la place de `ssh -L`, l'appairage, la fenêtre sur son API ; un projet, un agent du faux `claude` et sa réponse, tout sur le serveur ; le client fermé puis rouvert retrouve l'agent et lui parle encore).
- **Pas encore** : le service systemd et sa commande d'installation ; l'image Docker ; le tunnel et « Se connecter à un serveur » ; l'affichage de `secretsInFile` ; la release du binaire et sa mise à jour signée ; les équipes sur un serveur (`teams` n'est pas ouvert par `escouade-server`). Les quatre premiers points sauf le client : MS-3, ci-dessous.

### Le mode serveur, MS-3 (ESC-515, 2026-11-18) : la distribution

La page du site « Mode serveur » (`website/content/docs/*/server.md`) est le guide de l'utilisateur ; `deploy/README.md` dit les fichiers.

- **Les options en variables** (`server::parse_with`) : `ESCOUADE_SERVER_DATA`, `ESCOUADE_SERVER_PORT`, `ESCOUADE_SERVER_LISTEN`, `ESCOUADE_SERVER_ALLOW_HOSTS` ; une option donnée l'emporte. C'est ce qui fait que `docker exec <conteneur> escouade-server pair` trouve le dossier du serveur. `--allow-host <nom>` (`RemoteApi::allow_hosts`) ajoute un nom que le contrôle de `Host` accepte en plus du bouclage, pour un proxy TLS ; tout autre nom reste refusé. `--trust-proxy <adresse>` (`ESCOUADE_SERVER_TRUST_PROXIES`, `RemoteApi::trust_proxies`, ESC-631) déclare un proxy dont la dernière adresse de `X-Forwarded-For` dit le client : ses échecs sont comptés à part ; d’une autre adresse, cet en-tête n’est jamais lu.
- **Ce que le serveur dit de lui** (`server::status`) : `server-status.json` du dossier, réécrit toutes les 5 s et dès que change ce qui ferait attendre un redémarrage (`updates::busy`, comme le redémarrage automatique de l'app : un tour, une question, une tâche de fond, un lancement, un terminal servi depuis moins de 5 min…), retiré à l'arrêt propre ; son pid, sa version, l'adresse de l'API, son superviseur (`INVOCATION_ID` : systemd ; `ESCOUADE_SERVER_IMAGE` : l'image). `escouade-server health` (le `HEALTHCHECK`) vérifie qu'il est frais (30 s) et que le processus vit. Au démarrage sans appareil appairé, le journal dit comment appairer (`server::first_start_hint`), jamais le code.
- **La mise à jour** (`server::update`) : `escouade-server update [--to X.Y.Z [--downgrade]] [--beta] [--now] [--check]`. La version de `latest.json` (avec `--beta`, la plus haute de `latest.json` et de `beta.json`), jamais plus ancienne que la sienne sauf `--to X.Y.Z --downgrade` (SR1-07, ESC-640), l'archive `escouade-server-<v>-linux-<x64|arm64>.tar.gz` et sa `.sig` (le format de l'updater de Tauri : un fichier minisign en base64), vérifiée avec la clé publique de l'updater (`UPDATER_PUBLIC_KEY`, la même que `tauri.conf.json` : un test le tient) avant de rien toucher, son commentaire de confiance (signé) devant nommer cette archive (`file:<nom>`) ; chaque fichier de l'archive posé à la place du sien à côté du programme, l'ancien gardé en `.old` ; puis le serveur arrêté par SIGTERM une fois au repos (ou tout de suite avec `--now`, ou `m` à la question dans un terminal), et systemd (`Restart=always`) le relance. Dans l'image, il refuse : la mise à jour est une nouvelle image. Une autre adresse des releases par `ESCOUADE_SERVER_UPDATE_URL` (la signature est vérifiée pareil) ; une autre clé par `ESCOUADE_SERVER_UPDATE_PUBKEY` dans un build de développement seulement.
- **Le fait exposé au client** : le refus `version` porte `serverUpdate` quand c'est le serveur à mettre à jour (`proto::server_update` : `{how: "command", command: "escouade-server update --to <version du client>"}`, ou `{how: "image", command: "docker pull ghcr.io/…/escouade-server:<version> && docker compose up -d"}`) ; le client Rust d’ESC-537 le porte dans son `Problem::Version` (`serverUpdate`), et la fenêtre dans `connection.refusal.serverUpdate` (`transport.ts`, `serverUpdateOf`). L’écran « Mettre à jour le serveur » qui s’en sert est d’ESC-702 (ci-dessous).
- **L'image** (`deploy/Dockerfile`) : Debian 13 mince, le programme et l'amorce des plugins dans `/opt/escouade-server`, `git`, `openssh-client`, `curl`, `ca-certificates`, `tini` (PID 1), Node.js 22 et npm (copiés de l'image officielle `node:22-trixie-slim`), l'utilisateur `escouade` (uid 10001), sans sudo. `HOME=/data` : les données (`/data/.escouade`), les projets, les harness (`~/.local/bin` pour l'installeur de Claude Code, `NPM_CONFIG_PREFIX=/data/.npm-global` pour `npm install -g`) et leurs connexions sont dans le volume ; elle tourne `--read-only --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges`. Node est dans l'image plutôt que dans le volume : les harness de npm (Codex, Copilot CLI, Gemini CLI, OpenCode) le veulent, une nouvelle image le met à jour, et le volume ne garde que ce qui est à l'utilisateur ; Claude Code, lui, s'installe par son installeur natif, sans Node. Elle pèse 427 Mo décompressée, ≈ 150 Mo compressée (Debian et ses paquets ≈ 195, Node et npm ≈ 138, le programme et l’amorce ≈ 95). Sans `ESCOUADE_SERVER_LISTEN`, l'API n'écoute que sur 127.0.0.1 du conteneur ; les exemples mettent `0.0.0.0` et publient le port sur 127.0.0.1 de l'hôte seulement.
- **Mesures** (2026-11-18, l'image x64 sous podman) : au repos, les plugins chargés, ≈ 235 Mo et 106 tâches (processus et threads, ce que compte `pids_limit`) ; un agent du faux `claude` en plein tour (« flood 40s ») : ≈ 252 Mo et 113 tâches. Le vrai Claude Code pèse plus (non mesuré ici : il faut un compte). Conseillé : `mem_limit: 4g`, `pids_limit: 2048`, à monter avec le nombre d'agents en parallèle.
- **`deploy/`** : `docker-compose.yml` (le port sur 127.0.0.1, lecture seule, aucune capacité, `stop_grace_period: 60s`, les limites), `coolify/docker-compose.yml` (le même ; le domaine derrière Traefik par `SERVICE_FQDN_ESCOUADE_46480` et `ESCOUADE_SERVER_ALLOW_HOSTS=${SERVICE_FQDN_ESCOUADE}`, en commentaire, avec ses risques ; pas essayé sur un vrai Coolify), `install.sh`.
- **`install.sh`** : l'archive de la release (ou `--version`), sa SHA-256, sa signature (avec `minisign`, sinon `openssl` 3 : Ed25519 sur le BLAKE2b-512 du fichier, puis la signature globale du commentaire de confiance) ; le programme dans `~/.local/share/escouade-server`, un lien dans `~/.local/bin` (ou `/usr/local/bin` avec `--system`) ; le service de l'utilisateur (`systemctl --user`, `loginctl enable-linger`) ou du système (`--system`, l'utilisateur `escouade` créé, le programme à lui pour que `update` lancé par lui le remplace ; ce qu'il peut changer ne tourne jamais en root : sa version, `health` et `config` lui sont demandés par `runuser`, BC-9) ; `KillMode=mixed`, `Restart=always`, `TimeoutStopSec=90`, `UMask=0077`, `NoNewPrivileges` (et `ProtectSystem=full`, `PrivateTmp` pour le système). Relancé, il ne change que ce qui diffère. `--uninstall` garde les données, `--purge` les retire (avec `--system`, l'utilisateur et son dossier).
- **La release** (`release.yml`) : le job `server` (x64 sur `ubuntu-22.04`, arm64 sur `ubuntu-22.04-arm`, la glibc 2.35) construit en release, vérifie les bibliothèques et l'essai dans Debian nu, puis `scripts/server-release.sh` : l'archive (`scripts/server-package.sh`, le programme, l'amorce, la licence, des octets stables), sa SHA-256, sa signature par le CLI de Tauri avec la clé de l'updater, vérifiée aussitôt (`scripts/minisign-verify.mjs`), et l'image de l'architecture poussée par son empreinte seule. Les fichiers vont au brouillon (avec `install.sh`) ; `publish` attend ce job. Après la publication, `server-image` met les deux empreintes sous un index étiqueté `<version>` et `latest` (`beta` pour une bêta), atteste sa provenance (`attest-build-provenance`, poussée au registre) et la vérifie (`gh attestation verify oci://…`). Le job `attest` atteste les archives et `install.sh` avec le reste.
- **L'essai à blanc** (aucune release ni image publiée) : `scripts/server-release.sh` lancé ici pour x64 avec une clé jetable (`RELEASE_PUBKEY`) et sans `PUSH` : l'archive, sa signature vérifiée, l'image construite (podman, au format Docker : celui d'OCI perd le `HEALTHCHECK`). arm64 : le binaire croisé dans `rust:1-bookworm`, son archive signée et vérifiée, et `server-trial.sh` déroulé sous `qemu-aarch64` ; l'image arm64 n'a pas été construite ici (il faut l'émulation de binfmt dans la machine podman) : le job de la CI sur le runner arm64 la construit et l'essaie. Le chemin de publication (poussée au registre, index, attestation) ne se prouve qu'au premier tag : il n'utilise que le `docker` et le `gh` du runner.
- **Les essais** : Rust (`server_tests` : les variables et les options, `health` et `update` et leurs refus, les adresses des fichiers, la clé de l'updater partout, une signature qui ne vaut que pour son fichier et sa clé, l'archive posée fichier par fichier, le refus d'une archive sans programme ou qui sort de son dossier, l'état écrit puis retiré et le journal d'un nouveau serveur, le `Host` d'un proxy accepté et les autres refusés, la commande de mise à jour donnée au client ; `remoteapi_tests` : `serverUpdate`) ; Vitest (`transport.test.ts` : `connection.refusal.serverUpdate` ; `scripts/server-deploy.test.ts` : les jobs de la release, l'image et les exemples qui n'ouvrent rien, la clé partout, aucun exemple qui publie l'API ailleurs que sur 127.0.0.1) ; `scripts/server-image-test.sh` (l'image sur un volume neuf, lecture seule, sans capacité : santé, uid, `/data`, l'API sur 127.0.0.1, le journal, l'appairage par `exec` et un client du protocole (`scripts/server-image-client.mjs`), `--harness` : Claude Code installé dans le volume, `--measure`, l'arrêt propre, le redémarrage sur le même volume, `update` refusé) ; `scripts/server-install-test.sh` (systemd : `--system`, idempotent, relancé après que le compte du service a changé son programme sans jamais le lancer en root, une archive changée refusée, `update` vérifié puis relancé par systemd, `openssl` seul, `--uninstall`, `--purge`, le service d'un utilisateur). Le job « Server (Linux x64 / arm64) » de la CI lance les deux scripts.

### Le client, MS-3 (ESC-537, 2026-11-18) : « Se connecter à un serveur »

> Depuis EX-6 (ESC-876) : le tunnel, `~/.ssh/config`, l'appairage par SSH et ce dialogue sont retirés ; un serveur se joint par son adresse https (§ « Le retrait de SSH, EX-6 »).

La spec le décrit (« Escouade à distance › Se connecter à un serveur ») ; le parcours et les états viennent de [`SERVER-UX.md`](SERVER-UX.md) (§ 2, 3, 4), la direction était B (« les piles », S1), un serveur à la fois ; depuis ESC-732, le poste ou le serveur se choisit dans la barre de titre (direction A).

- **Les serveurs connus** (`src-tauri/src/servers/`, du bureau seulement) : `servers.json` dans les données de l'app (le nom de l'espace, l'hôte SSH, le port d'`escouade-server`, le nom de ce poste là-bas, la version et la machine vues, le dernier état), jamais de jeton. Le jeton : au trousseau du poste, une entrée par serveur (`server-token-<id>`), ou, sans trousseau (Linux), dans `servers-tokens.json` lisible du seul propriétaire ; jamais dans les réglages ni le journal.
- **`~/.ssh/config`** (`servers::sshconfig`) : les `Host` (plusieurs noms par ligne), `HostName`, `Port`, `User`, `ProxyJump`, `Include` (relatif à `~/.ssh`, avec `*` et `?`, 16 niveaux), la première valeur gagne, `Match` sauté ; sont proposés les noms sans motif qui ont un `HostName`. Rien d'autre n'est lu : ni clé, ni `known_hosts`.
- **Le tunnel** (`servers::tunnel`) : le `ssh` du système (sous Windows `System32\OpenSSH\ssh.exe`, sans console), `ssh -N -v -L 127.0.0.1:<port libre>:127.0.0.1:<port du serveur> <hôte>` avec `BatchMode=yes`, `StrictHostKeyChecking=yes` (sur la ligne de commande, il l'emporte sur la config : jamais une clé acceptée à la place de l'utilisateur), `ExitOnForwardFailure=yes`, `ServerAliveInterval=15`, `ControlMaster=no`, `ConnectTimeout=15`. Prêt quand `ssh` le dit (« Local forwarding listening on ») : rien n'est envoyé avant sur le port local. Un hôte tapé qui commencerait par `-` ou contiendrait un caractère de shell est refusé. Sa sortie est lue et classée : injoignable, clé inconnue ou changée, compte refusé, redirection interdite, pas d'Escouade (« open failed »), port local pris (un autre est pris), pas de `ssh`.
- **La surveillance** : le tunnel du serveur où est la fenêtre est relancé aux délais de la fenêtre (250 ms … 5 s), sur le même port local s'il est libre ; une fin que réessayer ne répare pas (une clé, un compte refusé) l'arrête et le dit. « Réessayer » relance aussitôt. Il s'arrête avec l'app.
- **La poignée de main** (`servers::client`) : sans jeton, pour savoir qu'Escouade répond et sa version (le refus `token` porte maintenant `serverVersion`) ; l'appairage par le code (tapé, ou « le lancer d'ici par SSH » : `escouade-server pair` lancé par le même hôte, cherché dans le `PATH`, `~/.local/bin`, `/usr/local/bin`, `/opt/escouade`, le code lu dans sa sortie) ; puis avec le jeton.
- **Ce que le serveur donne de plus** (§ 9) : `machine` dans le `welcome` (son nom et le compte du service), `ping`/`pong` (la latence de la barre d'état, et une connexion muette depuis 20 s dite coupée), la raison d'un code refusé (`reason` : `none`, `expired`, `wrong`, `wait` : trop d'essais faux dans la minute, le code vaut toujours ; `tries`, des serveurs d'avant ESC-654), une trace de chaque appareil révoqué (`remote-revoked.json` : son nom, quand, par qui, l'empreinte de son jeton, jamais le jeton ; les 32 derniers) rendue dans le refus `token` (`revoked`), et `unpair` : un appareil qui oublie le serveur se fait révoquer (S15).
- **La fenêtre** (`src/lib/transport.ts`) : au démarrage, elle demande au cœur du poste où se connecter (`server_link`) ; sur un serveur, elle parle à son API par le tunnel, et redemande le lien avant chaque essai. Les commandes des serveurs (`server_*`, `servers_*`) sont du poste (`desk`) : la fenêtre les fait toujours par son IPC. Passer d'une machine à l'autre recharge la fenêtre sur l'autre cœur ; l'app rouvre sur la dernière.
- **La CSP** de la fenêtre permet `ws://127.0.0.1:*`, et rien d'autre en WebSocket : le tunnel n'écoute que là.
- **Ce que voit l'utilisateur** : le dialogue (l'hôte, la connexion, l'appairage, l'espace), un état par échec, la machine dans la barre de titre (dès qu'un serveur est connu), la barre d'état (tunnel et latence, ou la reprise en ambre), le pied de la barre latérale, l'en-tête d'un terminal, « Nouveau projet » (sur un serveur, le sélecteur de dossier du poste disparaît : le chemin se tape, le navigateur des dossiers du serveur vient avec MS-4), l'envoi suspendu pendant une coupure (S10), l'écran d'un jeton révoqué ou d'une autre version, l'espace dans le rail (B), Réglages › Serveurs.
- **Les essais** : Rust (`servers_tests` : `~/.ssh/config` avec `Include` et `ProxyJump`, un hôte tapé, les options de `ssh`, la lecture de sa sortie, le port libre, chaque état contre un vrai `escouade-server` derrière le faux `ssh`, la coupure et la reprise sur le même port, l'appairage par code et par SSH, la révocation datée, l'oubli révoqué sur le serveur, le ping ; `locks_policies_tests` : `servers.allowed`) ; Vitest (`servers.test.ts`, `transport.test.ts`) ; e2e (`server-connect.spec.ts` : `escouade-server` derrière le faux `ssh` de `tests/fixtures/fake-ssh.mjs`, aux deux tailles).
- **Pas encore** : ce qui change de machine (MS-4 : le navigateur des dossiers du serveur…), la mise à jour du serveur depuis le client (le dialogue de version dit la commande), la palette de commandes (il n'y en a pas : l'entrée est dans le menu du « + » dès qu'un serveur est connu ou qu'un projet a été fermé, et dans Réglages › Serveurs), le menu du tray.

### La socket Unix, BC-5 (ESC-706, 2026-11-28)

> Depuis EX-6 (ESC-876) : le client de bureau ne joint plus la socket par SSH ; l'option `--socket` du serveur reste, pour un proxy de la même machine.

La spec le décrit (« Escouade à distance › Le mode serveur » et « Se connecter à un serveur ») ; la conception vient de [`BROWSER-CLIENT-STUDY.md`](BROWSER-CLIENT-STUDY.md), § 4, choix B3 (décision 355). Sur une machine où d'autres comptes existent, le port de la boucle locale est joignable par tous, et l'un d'eux peut le prendre pendant un redémarrage : le client revenu par son tunnel lui donnerait son jeton. Une socket dans un dossier `0700` ferme les deux.

- **`escouade-server --socket <chemin>`** (`ESCOUADE_SERVER_SOCKET`, `src-tauri/src/server/socket.rs`) : à la place du port ; il exclut `--port` et `--listen` (l'option de la ligne de commande passe devant la variable de l'autre), refusé sous Windows (`server::parse`), et un chemin que `ssh -L` ne lirait pas (relatif, un deux-points, plus de 103 octets) est refusé. Le dossier est créé en `0700` ; refusé s'il n'est pas à l'utilisateur, s'il est ouvert à d'autres ou s'il est un lien. Chaque dossier au-dessus, tel que le chemin le dit et tel qu'il est (`canonicalize`), appartient à l'utilisateur ou à root, sans bit d'écriture du groupe ni des autres, sauf un dossier collant de root (`ancestor_refusal`, `folder_refusal`). Un verrou (`<socket>.lock`, `flock`) : tenu, « un autre serveur écoute sur … » ; libre, une socket là est morte si rien n'y répond (remplacée), vivante sinon (gardée, même refus) ; autre chose à ce chemin n'est jamais retiré. La socket est en `0600`, liée avant le démarrage du cœur (un refus ne démarre rien), retirée à l'arrêt propre si son inode est toujours le sien.
- **L'API sur la socket** (`remoteapi::server`, `Listen::Unix`, Unix seulement) : ses connexions sont celles de la boucle locale (`Via::Loopback`, sans adresse : la source « ici »), le contrôle de `Host` et d'`Origin` inchangé.
- **Ce qui la suit** : `server-status.json` dit `socket` (et `api` son chemin) ; `escouade-server status [--json]` dit si le serveur tourne, sa version, `api` et `socket` (`status::Said`, rien d'autre) ; `health` vérifie en plus que la socket est là (sans s'y connecter : une connexion vide se lirait comme une poignée de main ratée dans le journal) ; `pair` dit la socket et le tunnel à la main. `devices`, `devices revoke`, `phone` et `update` passent par le dossier de données et le fichier d'état, comme sur un port : le service relancé par systemd reprend sa socket.
- **`install.sh`** : le service de l'utilisateur écoute sur `%t/escouade/server.sock` (`$XDG_RUNTIME_DIR`), celui du système sur `/run/escouade-server/server.sock` (`RuntimeDirectory=escouade-server`, `RuntimeDirectoryMode=0700`, à `User=`). `--port N` garde un port (un proxy, ou le repli) ; `--socket` y revient. Relancé sans l'une ni l'autre, il garde l'écoute de l'unité déjà là et le dit (« Listening kept as the service there does »). Une installation d'avant (`run` seul) reste sur son port, son unité inchangée. L'image Docker, `deploy/docker-compose.yml` et l'exemple Coolify restent sur le port : une socket ne traverse pas un conteneur sans monter un dossier de l'hôte, et un proxy parle TCP.
- **Le client de bureau** (`servers::tunnel::Remote`, `servers::Known::socket`) : à « Connexion », sans port tapé, il lit par SSH `escouade-server status --json` (`STATUS_COMMAND`, trouvé comme `pair`), jamais deviné (`%t` dépend de l'uid du serveur) ; un chemin que `-L` ne lirait pas, un serveur arrêté, sur un port ou plus ancien que `status` : le port. Un refus de SSH lui-même (clé d'hôte, compte, injoignable) est dit comme le tunnel le dirait. Le tunnel devient `ssh -N -L 127.0.0.1:<port libre>:<socket>`, avec les mêmes options sûres. `servers.json` garde `socket` à côté de `remotePort` ; à « Pas d'Escouade » en ouvrant l'espace, le client relit l'écoute une fois (le serveur réinstallé sur l'autre). Un serveur connu sur sa socket ne passe au port que s'il dit y tourner (`servers::Listening::Port`) : arrêté (un redémarrage, une mise à jour), plus ancien que `status`, sur une socket que `-L` ne lirait pas ou injoignable par SSH, il reste sur sa socket (BC-9) ; son port, libre pendant ce temps, pourrait être à un autre compte de la machine, qui recevrait le jeton du poste. La redirection refusée (`AllowStreamLocalForwarding no` : OpenSSH dit « open failed: administratively prohibited » à la connexion, le tunnel écoute quand même) est son propre état, `Why::SocketForwarding` (`classify_for`), que réessayer ne répare pas ; le dialogue dit le repli, `sh install.sh --port 46480` à copier, puis « Réessayer ». Un refus de redirection vers un port, vu de la même façon à la connexion, n'est plus pris pour « pas d'Escouade ».
- **La page du site** « Mode serveur » (fr, en) : la socket, le repli, et « Dépanner le tunnel » (la socket refusée, VS Code Remote-SSH qui prend le port, les plages réservées de Windows, l'utilisateur SSH qui n'est pas celui du service) ; « Se connecter à un serveur » dit la lecture par SSH.
- **Les essais** : Rust (`server_socket_tests` : l'option et ce qui l'exclut, refusée sous Windows ; les dossiers au-dessus ; sous Unix, le dossier `0700`, ouvert ou sous un dossier modifiable par d'autres refusé, un lien refusé, un fichier jamais retiré, le verrou, la socket morte remplacée, la vivante gardée, `0600`, retirée à l'arrêt ; un serveur sur sa socket : son état, `status --json`, un second serveur refusé, l'appairage par un code de `pair` et la poignée de main par la socket, `devices` qui le liste et `devices revoke` qui ferme sa connexion ; `servers_tests` : `-L` vers la socket et ses options, le refus classé, la socket lue de `status --json` et jamais un chemin que `-L` ne lirait pas, puis derrière le faux `ssh` (`tests/fixtures/fake-ssh.mjs` : `-L` vers une socket, `status --json`, `FAKE_SSH_NO_STREAMLOCAL` ou le fichier `no-streamlocal`) le tunnel vers la socket, l'appairage, `servers.json`, la fenêtre, un port tapé sans lecture, le refus avec sa commande, un serveur connu sur sa socket jamais cherché sur son port tant qu'il ne dit pas y tourner), Vitest (`servers.test.ts` : l'état et son repli, en français et en anglais), `scripts/server-install-test.sh` sous systemd (la socket du système : `0600`, dossier `0700`, dite par l'état, ouverte à son utilisateur et refusée à `nobody`, aucun port ; `--port`, gardé à la relance ; `--socket` ; la mise à jour sur la socket ; celle de l'utilisateur), l'e2e `server-connect.spec.ts` (« reaches a server on its Unix socket ») : sous Linux un vrai `--socket`, sous Windows (seul système où tournent les e2e) la socket jouée par le faux `ssh` sur un port ; le client y fait la même chose.

### Les clés SSH d'un serveur (ESC-4, 2026-11-29)

La spec le décrit (« Le mode serveur › Les clés SSH du serveur »). Réglages de l'espace › Clés SSH appelle `ssh_state`, `ssh_key_generate`, `ssh_key_import`, `ssh_key_delete`, `ssh_host_scan`, `ssh_host_accept`, `ssh_host_remove`, `ssh_config_save`, `ssh_config_remove`, `ssh_key_use_for` (« Utiliser pour… », ESC-10) et `ssh_test` (`src-tauri/src/sshkeys.rs`, les commandes dans `commands.rs`), toutes de la portée `computer`, vérifiée encore dans la commande (`ssh_caller`) : un téléphone est refusé, et le refus d'un appareil qui passerait est journalisé. Elles agissent sur `~/.ssh` du compte du cœur (`/data/.ssh` dans l'image), jamais du poste. Une clé privée n'est jamais rendue, ni écrite au journal `ssh-keys.jsonl` des données ; les arguments d'un appel ne vont jamais au journal de l'API. Les programmes : le `ssh` du système (`System32\OpenSSH` sous Windows) et `ssh-keyscan`, `ssh-keygen` à côté ; dans un build de développement, `ESCOUADE_SSH_DIR` (le dossier des clés), `ESCOUADE_SSHKEYS_FAKE` et `ESCOUADE_SSHKEYS_NODE` (le faux `ssh`/`ssh-keyscan` des e2e, `tests/fixtures/fake-ssh-tools.mjs`). Les essais : Rust (`sshkeys_tests` : générer, lu par le vrai `ssh-keygen`, la privée jamais rendue ; importer, `0600`, chiffrée refusée ; supprimer ; `known_hosts` montré avant d'écrire, comparé aux empreintes publiées ; le bloc entre ses marqueurs ; le formulaire vérifié ; « Tester » jugé ; la porte et sa ligne ; aucun outil MCP ; le journal sans clé ; `remoteapi_tests` : la portée refusée à un téléphone), Vitest (`SshKeysPage.test.ts`), l'e2e `server-ssh-keys.spec.ts`.

### Les harness d'un serveur (ESC-733, 2026-11-29) : la commande de son système et « Installer »

L'accueil (`welcome.machine`) dit le système du serveur (`os` : `windows`, `mac`, `linux` ; absent d'un serveur d'avant, que la fenêtre prend pour un Linux). Réglages › Comptes et harness de l'espace d'un serveur montre donc la commande d'installation de ce système, même depuis un poste Windows (`src/lib/harness-install.svelte.ts`, `spaceOs`). « Installer » appelle `harness_install` (servie à un poste seulement : la portée `computer`, vérifiée encore dans la commande), qui lance la commande du manifeste du plugin, jamais un texte du client, sur la machine du cœur, dans son HOME, par PowerShell sous Windows et `sh -c` ailleurs, jamais en root ; sa sortie va dans un fichier des données que `harness_install_status` relit pendant qu'elle tourne. À la fin, le PATH du jour est relu et les versions oubliées : le harness est trouvé dans `~/.local/bin` ou `~/.npm-global/bin` du HOME du serveur sans réglage. Le journal `harness-installs.jsonl` garde chaque départ, refus et fin (quand, l'appareil, la commande, le plugin, l'état, le code). Repli : la même commande dans le terminal du conteneur (`docker exec -it -u escouade escouade bash`).

### Le serveur sans terminal (ESC-1, 2026-12-03)

Après l'installation et le premier appairage, plus aucun geste ne demande un shell sur le serveur. La spec le décrit (« Le mode serveur › Sans terminal après l'installation »).

- **L'état et le journal** : Réglages › Général de l'espace d'un serveur (`ServerState.svelte`) appelle `server_overview` (le fichier `server-status.json` du serveur, la plateforme, le nombre d'appareils) toutes les 5 s, et `server_logs` (la fin de `server.log`, puis de `server.1.log` s'il en faut plus ; 512 Kio lus au plus par fichier) à l'ouverture et sur « Rafraîchir ». Le journal du serveur n'a ni code, ni jeton, ni secret, mais nomme appareils et projets : les deux commandes sont de la portée `computer`, vérifiée encore dans la commande (`admin_caller`).
- **Les appareils** : Réglages › Appareils (ESC-539) crée un code après une confirmation (« Créer un code d'appairage ? ») et retire un appareil après la sienne. `remote_pair_code` et `remote_device_revoke` passent aussi par `admin_caller`.
- **Le journal des gestes** : `server-admin.jsonl` des données (`src-tauri/src/server/admin.rs`) garde chaque code créé (qui, jusqu'à quand, jamais le code), chaque appareil retiré (qui, lequel) et chaque refus d'un appareil qui n'est pas un poste (lequel, la commande) ; chaque ligne va aussi au journal du serveur (`server admin: …`).
- **La nouvelle image** : rien ne se remplace dans le conteneur. La commande donnée est `docker compose pull && docker compose up -d` (`autoupdate::image_command`), qui reprend l'étiquette du Compose (`2.3`, `beta`) ; celle d'avant tirait `:X.Y.Z` et laissait l'étiquette du Compose où elle était. Sur Coolify (`ESCOUADE_SERVER_PLATFORM=coolify` du Compose de `deploy/coolify/`, ou une variable `COOLIFY_*`), l'état (`platform`) et le refus des versions (`serverUpdate.how` à `coolify`) le disent, et Escouade donne son bouton, « Advanced › Pull Latest Images & Restart », sans commande. C'est dit au moment où la version arrive (Réglages › Général) et quand le poste, déjà à jour, ne peut plus parler au serveur (le refus des versions).
- **Ce qui reste au terminal** : l'installation (l'image ou `install.sh`, le compte du tunnel SSH) et le premier code ; les lignes `extra_hosts` du Compose (`gate-hosts`) ; `health` et `via`, qui ne sont pas des gestes. L'entrée d'une machine dans l'équipe (`team pair`) et l'Overseer d'équipe (`team overseer`) passent dans Escouade par ESC-34 (ci-dessous) ; la sauvegarde y est passée avec ESC-35, la restauration avec ESC-78 (ci-dessous).
- **Les essais** : Rust (`server::admin::tests` : Coolify lu, la fin du journal sur deux fichiers, une longue ligne coupée, le journal ; `remoteapi_tests` : la portée refusée à un téléphone, le refus journalisé, l'état, la fin du journal, le code et le retrait journalisés sans le code), Vitest (`ServerState.test.ts`, `spaces.test.ts`, `update-server.test.ts`), les e2e `server-admin.spec.ts` et `server-update.spec.ts`.

### La machine de l'équipe sans terminal (ESC-34, 2026-12-05)

Les deux derniers gestes de `escouade-server --help` qui demandaient le terminal du conteneur passent dans les réglages de l'espace du serveur. La spec le décrit (« Le mode serveur › Sans terminal après l'installation »).

- **Entrer dans l'équipe comme machine** : Réglages › Général › « L'équipe de … » (`ServerTeam.svelte`). `server_team_pair` laisse la demande de `team pair` au serveur par `teampair::ask` (`teams/team-pair.json`, lisible du seul utilisateur du service), que `teampair::watch` du serveur prend et joue par `Teams::pair_join` : le même PAKE et la même entrée sous le rôle de service, aucun autre chemin cryptographique. La commande rend l'id de la demande ; la fenêtre appelle `server_team_pair_answer` toutes les secondes (`teampair::answer`, qui ne prend que la réponse de cet id et la retire), jusqu'à 160 s, puis `server_team_pair_cancel` (`teampair::forget`, qui ne retire que la demande de cet id). Les six mots ne vont qu'à la fenêtre ; le journal garde qui a demandé, le serveur d'équipe et le nom de l'équipe sur le serveur (`--name`), puis l'équipe ou le refus, jamais le code ni les mots.
- **L'Overseer d'équipe** : Réglages › Overseer › « Overseer d'équipe de … » (`ServerTeamOverseer.svelte`), relu toutes les 5 s. `server_team_overseer_set` (`on` avec `engine` et `model`, `off`, `stop`) écrit le réglage par `teamoverseer_core::apply`, la fonction que prend aussi `team overseer` : le serveur le relit à sa passe et le juge par les stratégies (`overseer.enabled`, `overseer.engines`, `overseer.model`), comme en ligne de commande. Un harness n'est qu'un id (lettres, chiffres, `-`, `_`, `.`, 40 au plus) : le cœur garde chaque id qu'il rencontre. `server_team_overseer` dit le réglage et ce qu'il fait par `teamoverseer::status_text_for(…, Reader::Window)` : les mêmes lignes que `status`, sans les commandes du terminal.
- **Portée et journal** : les cinq commandes sont de la portée `computer` (`remoteapi/list.rs`), vérifiée encore par `admin_caller` ; un refus d'un téléphone va à `server-admin.jsonl` avec la commande. Chaque geste qui change quelque chose est confirmé dans la fenêtre et journalisé (`team-pair`, `team-pair-answer`, `team-pair-cancel`, `team-overseer`). D'un cœur qu'aucun serveur ne fait tourner (pas de `server-status.json`), ces gestes sont refusés et `server_team_overseer` rend `null`.
- **L'administrateur** : l'écran « Inscrire une machine de l'équipe » dit le geste sans terminal à côté de la commande.
- **Les essais** : Rust (`remoteapi_tests` : la portée refusée à un téléphone pour les cinq commandes, le refus journalisé, rien laissé au serveur après un refus, la demande transmise et sa réponse prise une fois, l'abandon, l'Overseer allumé avec son harness et son modèle, arrêté, éteint, rallumé, un harness qui n'est pas un id refusé, le journal sans le code ni les mots ; `teamoverseer::tests` : les mots de la fenêtre), Vitest (`ServerTeam.test.ts`), l'e2e `server-admin.spec.ts`.

### Sauvegarder le serveur (ESC-35, 2026-12-05)

La sauvegarde du serveur se fait depuis un poste appairé, serveur en marche, sans terminal. La spec le décrit (« Le mode serveur › Sauvegarder le serveur ») ; la décision proposée est dans `.escouade/decisions`.

- **Qui porte quoi** : le serveur archive (`src-tauri/src/server/backup.rs`), le poste chiffre (`src-tauri/src/backupseal.rs`), la fenêtre porte les octets de l'un à l'autre (`src/lib/server-backup.ts`, l'écran `ServerBackup.svelte` dans Réglages › Général de l'espace d'un serveur). Côté serveur : `server_backup_start` (les parties, l'état enregistré d'abord, un fil qui parcourt), `server_backup_read` (le morceau suivant, environ 1 Mio brut, vide à la fin ; 8 morceaux d'avance au plus, en mémoire) et `server_backup_end` (ce qu'elle a gardé). Les trois sont de la portée `computer`, vérifiée encore dans la commande (`admin_caller`), et journalisées dans `server-admin.jsonl` (`backup-start` : qui, les projets ou non, les parties ; `backup` : les octets envoyés, les fichiers, les bases, les fichiers changeants ; `backup-stopped`). Côté poste, `backup_seal_open`, `backup_seal_write` (en-tête `x-handle`), `backup_seal_finish` et `backup_unseal` sont du poste seulement (`desk`) : ils écrivent un fichier choisi dans le dialogue « Enregistrer sous » (`poste().pickSave`, la permission `dialog:allow-save`).
- **Ce qui s'archive** : le dossier des données, les entrées du HOME du serveur qui tiennent les harness et leurs comptes (`HOME_ENTRIES` : `.claude`, `.claude.json`, `.codex`, `.copilot`, `.gemini`, `.cursor`, `.grok`, `.vibe`, `.config/opencode`, `.local/share/opencode`, `.config/gh`, `.config/glab-cli`, `.config/git`, `.ssh`, `.gitconfig`, `.git-credentials`), et, sauf case décochée, le dossier de chaque projet et le worktree de chaque agent ; une partie dans une autre est laissée à l'autre. Laissés : `node_modules`, un dossier marqué d'un `CACHEDIR.TAG`, les dossiers `cache`, `plugin-temp`, `agent-temp`, `tools` et `backup-temp` des données. Dans l'archive : `home/…` pour ce qui est sous le HOME, `outside/<chemin>` sinon.
- **Cohérente en marche** : `save_now` d'abord ; chaque fichier de 32 Mio au plus lu en entier, relu (deux fois au plus) quand sa taille ou sa date ont bougé pendant la lecture, et dit « changé » s'il bougeait encore ; un plus grand lu à la taille qu'il avait (complété de zéros s'il a raccourci). Une base SQLite (son en-tête) est copiée par `VACUUM INTO` sur une connexion en lecture seule (une transaction de lecture, la WAL comprise) dans `backup-temp` des données, archivée puis retirée ; ses `-wal`, `-shm`, `-journal` sont laissés. Les verrous de git (`*.lock` sous `.git`) sont laissés. Un agent en plein tour peut être pris à moitié, comme après une coupure : l'écran le dit avant (`server_overview.turns`) et donne après les fichiers changeants.
- **Le format** (`.escouade-backup`) : une ligne `ESCOUADE-BACKUP 1`, une ligne JSON (`kdf` `pbkdf2-hmac-sha256`, `rounds` 600 000, `salt` de 16 octets, `aead` `chacha20-poly1305`, `content` `tar.gz`, le nom et la version du serveur, la date), puis des trames : une longueur `u32` gros-boutiste et un bloc de 1 Mio au plus scellé par ChaCha20-Poly1305 (ring), son nonce le numéro du bloc puis un octet « dernier » (le STREAM d'age), la ligne JSON en données associées. Une clé par fichier (son sel) : le compteur est un nonce sûr. Un bloc changé, déplacé, retiré, des octets après le dernier, une tête changée ou une phrase fausse n'ouvrent rien. La phrase de passe (12 caractères au moins) ne quitte jamais le poste.
- **La restauration** : « Ouvrir une sauvegarde… » (`OpenBackup.svelte`, dans Réglages › Général d'un serveur et dans Réglages › Serveurs, pour un serveur perdu) écrit le `tar.gz` sur le poste ; il se verse dans un volume neuf, conteneur arrêté, sur l'hôte (`tar -xzf … --strip-components=1 --numeric-owner home`). La restaurer aussi depuis Escouade, d'un poste appairé sur un serveur neuf, est choisi (a-92, A) et fait par ESC-78 (« Restaurer le serveur », ci-dessous) ; l'hôte reste le geste de secours.
- **Le chiffrement** : PBKDF2-HMAC-SHA256 et ChaCha20-Poly1305 sont des algorithmes déjà déclarés à l'ANSSI (le second par TLS) ; la sauvegarde chiffrée est une fonction de confidentialité de plus, à signaler pour la déclaration.
- **Les essais** : Rust (`backupseal::tests` : la phrase courte refusée, l'aller-retour sur des tailles de bloc, la tête, un fichier coupé, changé, aux blocs échangés ou allongé refusé, le fichier écrit à côté puis à sa place ; `server::backup::tests` : les parties, ce qui est laissé, la base en WAL copiée ouverte, le flux par morceaux et sa fin, l'arrêt avant la fin ; `remoteapi_tests` : la portée refusée à un téléphone et journalisée, `desk-only` à distance, un cœur qui n'est pas un serveur refusé, l'archive entière et son journal), Vitest (`server-backup.test.ts`, `ServerBackup.test.ts`, `poste.test.ts`), l'e2e `server-backup.spec.ts`.

### Restaurer le serveur (ESC-78, 2026-12-05)

Suite d'ESC-35 : la sauvegarde d'un serveur se remet depuis Escouade, d'un poste appairé, sur un serveur neuf, sans terminal. La spec le décrit (« Le mode serveur › Restaurer le serveur ») ; la décision proposée est `la-restauration-du-serveur-se-fait-aus` dans `.escouade/decisions`. Après l'installation, il ne reste au terminal que l'installation elle-même et le premier code.

**L'étude, ses choix :**

- **Sur quel serveur.** Un serveur neuf seulement : installé et appairé, sans projet ni agent, sans restauration déjà prête (`restore::check`, `restore::refusal`). Le serveur le vérifie au début (`server_restore_start`) et à la fin (`server_restore_finish`), un agent ou un projet ayant pu naître entre les deux ; chaque refus est journalisé (`restore-refused`). Un serveur en usage est refusé, jamais fusionné : deux états mêlés (deux Kanbans, deux jeux de comptes, deux listes d'appareils) n'auraient pas de sens sûr. Pour remplacer un serveur en usage, on en installe un neuf.
- **Le geste.** Réglages › Général de l'espace du serveur, « Restaurer une sauvegarde… » (`ServerRestore.svelte`) : l'écran lit d'abord `server_restore_check` et dit pourquoi il refuse ; sinon la phrase de passe, puis « Choisir la sauvegarde et restaurer » (le dialogue « Ouvrir » du poste), qui est la confirmation. Les commandes sont de la portée `computer` (`remoteapi/list.rs`), vérifiée encore dans la commande (`admin_caller`) : un téléphone et un navigateur sans cette portée sont refusés, et leur refus journalisé. Le journal `server-admin.jsonl` garde `restore-start` (qui, la taille), `restore-ready` (les fichiers, les octets, les projets, les comptes), `restore-stopped`, `restore-refused` (pourquoi), puis, dans le dossier restauré, `restore` ou `restore-undone`.
- **Où se déchiffre la sauvegarde.** Sur le poste (`backup_restore_open`, `backup_restore_read`, `backup_restore_close`, du poste seulement) : la phrase de passe ne le quitte pas. Le premier bloc est ouvert tout de suite (une phrase fausse est dite avant tout envoi). Les blocs déchiffrés (1 Mio au plus) montent en corps bruts dans la connexion de l'espace (`server_restore_write`, en-tête `x-restore`), comme `backup_seal_write`. La fin n'est dite qu'après le dernier bloc authentifié : un fichier coupé est une erreur, jamais une fin, et le serveur jette ce qu'il a reçu.
- **Ce que le serveur vérifie avant d'écrire quoi que ce soit** (`restore::verify`, sur l'archive reçue à part, lue en entier une fois) :
  - les noms : en UTF-8, relatifs, sans `..`, sous `home/` ou `outside/` (sous Windows, ni `\` ni `:`) ;
  - les types : des fichiers, des dossiers et des liens symboliques, rien d'autre (ni lien dur, ni périphérique, ni tube) ;
  - la forme d'une sauvegarde d'Escouade : sa première entrée est un dossier (le dossier des données, première partie de `backup::parts`), qui contient `state.json` ;
  - les liens : la cible, résolue à l'endroit où le lien sera posé, reste dans le HOME du serveur, son dossier des données ou le dossier de son propre projet ; rien ne s'écrit sous un lien (une entrée dont le chemin passe par un lien de l'archive est refusée) ;
  - `outside/…` : seulement le dossier d'un projet ou d'un worktree que nomme le `state.json` de la sauvegarde, absent de ce serveur (sinon il ne serait pas neuf), dont le parent existe, hors des dossiers du système (`/etc`, `/usr`, `/var/lib`…) et jamais sous Windows (ses sauvegardes n'ont pas de lecteur) ;
  - la place : la taille annoncée (celle du fichier scellé) avant de recevoir, la taille dépliée ensuite (la somme des fichiers), chacune avec 5 % et 64 Mio de marge, sur le disque du dossier des données.
  Une archive refusée ne laisse rien : le dossier à part est retiré, rien de vivant n'a été touché.
- **Comment le serveur écrit.** À part, à côté du dossier des données, sur son disque : `<données>.restore/` (l'archive reçue, puis son arbre `tree/`, déplié par `tar` qui refuse en plus d'écrire hors de l'arbre ou à travers un lien). Puis il s'arrête une seconde et demie après sa réponse, comme pour une mise à jour (`restore::restart_soon`, le motif « restore ») : Docker (`restart: unless-stopped`), Coolify et systemd (`Restart=always`) le relancent. Sans superviseur, l'écran le dit avant : il faut alors relancer `escouade-server` à la main.
- **La bascule, sans perdre ses données vivantes** (`restore::on_start`, au démarrage, avant que le dossier des données soit tenu et que le journal s'ouvre). Chaque partie de l'arbre prend la place de la vivante, qui part dans `<données>.before-restore/<n>` : le dossier des données entier, chaque partie du HOME entière (un dossier qui a sa propre entrée dans l'archive, `.claude`, `.ssh`, `.config/gh`…), un dossier créé seulement pour ce qu'il contient (`.config`) fusionné, chaque dossier `outside/`. L'avancement est écrit après chaque partie. Les appareils appairés au serveur neuf (leur ligne de `remote-devices.json`, leur jeton et leurs clés de `secrets.json`) sont ajoutés à ceux de la sauvegarde, et son journal ajouté à la fin du journal restauré. Quand le serveur sert de nouveau (`restore::confirm`, après `ready`), l'ancien est retiré. Un démarrage qui n'y arrive pas laisse la bascule en cours : le démarrage suivant la défait (les dossiers d'avant remis, ceux de la sauvegarde retirés), écrit `undone` et le journalise. La défaite est rejouable : un dossier d'avant n'est remis que tant qu'il est encore à part.
- **Ce que voit le poste après.** Le transport se reconnecte tout seul, avec le jeton du poste, gardé dans les appareils restaurés : pas de nouvel appairage. Ceux de la sauvegarde y sont aussi, avec leurs jetons : un autre poste appairé à l'ancien serveur se reconnecte s'il pointe ici. L'écran attend la reconnexion, puis lit `server_restore_status` (`server-restore.json` des données) : « Serveur restauré : N fichiers, P projets, comptes : .claude, .codex… », ou pourquoi c'est défait. Les programmes des harness ne sont pas dans la sauvegarde (seulement leurs dossiers et leurs comptes) : « Installer » dans Réglages › Comptes et harness de l'espace les remet.
- **Le chiffrement.** Les mêmes algorithmes qu'ESC-35 (PBKDF2-HMAC-SHA256, ChaCha20-Poly1305 de ring), dans l'autre sens et sur le poste : rien de nouveau à déclarer à l'ANSSI.
- **Ce qui reste à l'utilisateur** (« À toi ») : garder ou non, dans le serveur restauré, les appareils appairés au serveur neuf. Fait par défaut : les garder (le poste qui restaure reste connecté). L'autre choix : ne garder que ceux de la sauvegarde, et réappairer le poste.
- **Le secours sur l'hôte** reste dans la doc du site (« Restaurer », « Sur l'hôte ») : le `tar.gz` d'« Ouvrir une sauvegarde… » versé dans un volume neuf, conteneur arrêté.

**Les essais** : Rust (`server::restore::tests` : les noms, liens, types et dossiers `outside/` refusés, un lien dans le HOME et un projet hors du HOME pris, une archive refusée qui ne laisse rien, la taille annoncée tenue, l'arbre et ses parties, la bascule au démarrage, les appareils et le journal gardés, la confirmation qui retire l'ancien, la défaite d'un serveur qui n'a pas servi, rejouée sans perte ; `backupseal::tests` : la lecture par blocs, la phrase fausse dite d'abord, un fichier coupé qui n'a pas de fin ; `remoteapi_tests` : la portée refusée à un téléphone et journalisée, `desk-only` à distance, un serveur en usage refusé et journalisé, la restauration entière par l'API et son journal), Vitest (`server-backup.test.ts`, `ServerRestore.test.ts`), l'e2e `server-restore.spec.ts` (un serveur sauvegardé, changé, restauré, redémarré, le poste reconnecté qui voit ce qui a été remis).

### Envoyer un projet sur un serveur (ESC-8, 2026-12-03) : « Envoyer sur un serveur… »

Un projet du poste et son Kanban passent sur un `escouade-server` en un geste, depuis le menu du projet (son nom dans la barre de titre, sa tuile du rail), dès qu'un serveur est connu et que la fenêtre est sur le poste. La spec le décrit (« Le mode serveur › Envoyer un projet sur un serveur ») ; la décision proposée est dans `.escouade/decisions`.

- **Qui porte l'envoi** : la fenêtre (`src/lib/send-to-server.ts`, l'écran `SendToServerModal.svelte`). Elle lit le poste par son cœur (`send_plan`, `send_export`, `send_file`, `send_bundle`, `send_mark`, `send_push` : `src-tauri/src/sendproject.rs`) et parle au serveur par la connexion de son espace (`callIn` de `spaces.svelte.ts`, dans le tunnel), à ses commandes `receive_*` (`src-tauri/src/receiveproject.rs`). Aucun client Rust de plus : le transport des espaces porte déjà les corps bruts (trames `Body`, ESC-495), que `callIn` passe avec leurs en-têtes.
- **Le dépôt** : le serveur clone l'adresse de `origin` sur la branche du poste, avec ses propres clés (`team_projects::clone_one`), dans son dossier des projets (`receive_probe` le propose, libre : `facturation-2` si `facturation` est pris) ; une branche jamais poussée prend la branche par défaut, et l'écran le dit avant. Un refus d'accès revient comme tel (`Arrived::NoAccess` : l'hôte, le port, ssh ou https, un hôte inconnu) : l'écran appelle alors les commandes des clés SSH du serveur (ESC-4 : `ssh_state`, `ssh_key_generate`, `ssh_host_scan`, `ssh_host_accept`), montre la clé publique et la page de la forge où la coller, puis « Réessayer ». Sans `origin`, le dépôt part en bundle git (`git bundle create --all`, 60 Mo au plus, sous les 64 Mo d'un corps de l'API), cloné puis sa remote retirée.
- **Déjà sur {serveur}** : un projet du serveur dont `origin` a la même clé (`catalog::key` : hôte et chemin, quelle que soit sa forme, https ou ssh), ou celui que ce même appareil a envoyé en bundle (`received-projects.json` des données). L'écran propose « L'ouvrir » ou « Envoyer seulement le Kanban ».
- **Le Kanban** : par l'API, jamais par des fichiers du dépôt. Les colonnes au choix (« Fait » décoché d'abord ; « En revue » va avec « À tester »). Chaque ticket part nettoyé de ce qui est du poste (son agent, son compte, son intégration, sa PR, son partage) et arrive comme un ticket du serveur, sans `shared` ni `team` : le pilote auto et le MCP du serveur le lancent. Ses clés sont gardées, la suite des numéros reprend après la plus haute ; un ticket dont la clé est déjà là n'est pas refait. Les dépendances (`after`) sont refaites avec les ids du serveur. Un ticket « En cours » arrive arrêté (bloqué, « Reprendre » le lance là-bas) ; son agent reste sur le poste. Les images et les fichiers joints suivent un par un, en corps brut ; au-delà de 20 Mo, ils restent sur le poste et l'écran le dit. Les tickets partagés par le dépôt (ESC-190) suivent par git, ceux d'une équipe restent avec elle : comptés à part.
- **L'identité** : `receive_board` reçoit celle du poste (`user_id`, nom) ; le serveur la prend quand la sienne était vide ou tirée au hasard (pas celle de son propre e-mail git), pour que les tickets partagés y soient aussi « à moi ».
- **Déplacer ou Copier** : « Déplacer » (par défaut) marque chaque ticket envoyé `sent_to` sur le poste : sa carte dit « Sur {serveur} », ni le pilote auto ni « Lancer » ni « Reprendre » ne le lancent plus, « Reprendre ici » le rend au poste (`ticket_take_back`). « Copier » ne marque rien.
- **Ce qui suit encore** : ce qui est dans git (`.escouade.yml`, `.escouade/`) ; les réglages du projet gardés par le cœur (`sendproject::COPIED` : nom, couleur, tuile, harness, réglages du Kanban dont le modèle, parties, « Projet privé », worktrees et branches…), jamais l'id, le chemin, les comptes (`account`, `remoteControl`), les intégrations, le chef ni le logo. **Ne suivent pas**, et l'écran le dit en une ligne : les conversations et les agents du poste, les comptes, les secrets.
- **Les permissions** : les douze commandes sont de la portée `computer` (`remoteapi/list.rs`) ; les `receive_*` la vérifient encore (`receiveproject::caller`) et journalisent chaque geste et chaque refus dans `received-projects.jsonl` des données. Aucun outil MCP n'envoie un projet ni un Kanban.
- **Les essais** : Rust (`sendproject_tests` : le clone sur sa branche avec les réglages copiés, retrouvé par son origin, le refus d'accès puis la reprise, le bundle par l'API, le Kanban par l'API avec ses clés, critères, dépendances, joints et l'identité, lançable par le pilote auto, rien dans le dépôt, « Déplacer » et « Copier », les tickets partagés et les gros fichiers qui restent, un téléphone refusé et le journal, aucun outil MCP), Vitest (`src/components/servers/send-to-server.test.ts`), l'e2e `server-send.spec.ts`.

### Les espaces, MS-5 (ESC-539, 2026-11-18) : plusieurs serveurs dans un même Escouade

La spec le décrit (« Escouade à distance › Les espaces ») ; la conception vient de [`SERVER-UX.md`](SERVER-UX.md) (§ 5, 6, 7), la direction était B (« les piles », S1), remplacée pour le placement par l'aiguillage de la barre de titre (direction A, ESC-732), avec « Partout » d'où l'on répond sans changer d'espace (S8 et S9 suivent B).

- **Un tunnel par serveur** (`servers::Servers`, `live` par serveur) : chaque serveur connu a le sien, ouvert au démarrage (`resume` → `ensure`, sauf s'il est refusé par la stratégie ou n'a plus de jeton), tenu avec ses propres essais ; aller sur ce poste ne le ferme pas, « Retirer » le ferme. `open` passe par le tunnel déjà tenu (une poignée de main avec le jeton), sinon en ouvre un. `link_of(id)`, `links()` ; `server_retry` d'un espace ne relance que son tunnel.
- **La fenêtre lit les autres espaces** (`src/lib/spaces.svelte.ts`) : une `RemoteTransport` par serveur, chacune son état (`connectionOf`) et sa reprise, ou l'IPC de ce poste quand la fenêtre est sur un serveur ; toutes les 3 s, `space_glance`.
- **`space_glance`** (servie, `src-tauri/src/glance.rs`) : ce qui attend (le nombre, les agents qui attendent avec leur première demande coupée à 400 caractères, ceux au travail, 40 au plus, les demandes de la boîte « À toi », 20 au plus, les projets nommés, les couleurs des trois premiers), jamais une conversation. `counts: true` (la stratégie de ce poste), ou `servers.aggregateView` à `false` sur le cœur lui-même : les nombres seuls. `contentless` dit `servers.contentlessNotifications` du cœur.
- **Les appareils** (servies) : `remote_devices`, `remote_device_revoke` (l'appareil de la connexion qui le demande gardé dans la trace, ceux nés de lui révoqués avec lui ; l'API ferme leurs connexions à sa relecture, 2 s ; un appareil parti de lui-même, `unpair` ou « Oublier ce serveur », est révoqué seul mais **garde sa lignée** (ESC-951) : `remote_devices` le rend avec `leftAt` tant qu'un appareil né de lui reste appairé, `escouade-server devices` le dit « parti », et le révoquer, ou révoquer l'appareil dont il était né, révoque ceux nés de lui ; gardé dans `remote-devices-left.json` sans jeton ni clé, oublié quand sa lignée finit, son départ au journal d'administration (`left`, avec les appareils qui restent), et dit aux autres postes par les événements de l'état (`deviceLeft` : son id, son nom, les appareils nés de lui qui restent ; ESC-971) : la fenêtre le dit dans une notification qui porte « Retirer ce qui est né de lui », ouvre Réglages › Appareils sur sa confirmation), `remote_pair_code` (S5 revu par ESC-630 : un code de 10 minutes ; depuis les portées des appareils, donné à la fenêtre du cœur et à tout appareil de portée poste, refusé à un téléphone, voir « Les portées des appareils »).
- **Un espace dans sa fenêtre** (`servers::window`, `space_window`, du bureau) : une `WebviewWindow` `space-<id>` (`space-here` pour ce poste) sur `index.html?space=<id>` ; son transport demande `server_link { space }`. Une par espace (S14) ; la capacité `default` couvre `space-*` ; la fermer la ferme (la principale va seule au tray).
- **Les notifications** : une demande nouvelle d'un autre serveur, vue par sa lecture, est notifiée par `space_notify` (du bureau : les réglages de ce poste, le son, le toast, un clic qui émet `space-focus` à la fenêtre principale) ; celles du cœur de ce poste disent « Ce poste · … » dès qu'un serveur est connu (`TauriHost::notify`).
- **Les stratégies** (`escouade-policy`, plus « à venir ») : `servers.personalSpace` à `false` refuse tout serveur hors de `servers.allowed` (aucun sans liste) ; `servers.aggregateView`, `servers.contentlessNotifications` s'appliquent aux serveurs de travail (de `servers.allowed`, ou tous sans liste). `servers_view` porte les verrous de ce poste, que la fenêtre lit même sur un serveur.
- **La mémoire de trois connexions** : mesurée par l'e2e `spaces.spec.ts` (le processus de l'app et le tas JS de la fenêtre, un espace contre trois), notée au bilan du ticket.
- **Les essais** : Rust (`servers_tests` : deux `escouade-server` derrière le faux `ssh`, chacun son tunnel, la coupure de l'un sans l'autre — `down-<hôte>` et `cut-<hôte>` du faux `ssh` —, sa reprise seule, l'oubli qui ne ferme que le sien ; `glance_tests` ; `locks_policies_tests` : `servers.personalSpace`) ; Vitest (`spaces.test.ts`) ; e2e (`spaces.spec.ts`, `test.use({ sshServer: 2 })`, aux deux tailles).

### Ce qui change de machine, MS-4 (ESC-538, 2026-11-18)

La spec le décrit (« Escouade à distance › Ce qui change de machine »), avec les pages Nouveau projet, Conversation (les fichiers envoyés), Comptes et Notifications. Les choix S12 et S13 sont ceux par défaut de [`SERVER-UX.md`](SERVER-UX.md) § 7. Sur ce poste, rien ne change.

- **Les dossiers du serveur** (`src-tauri/src/serverfolders.rs`, servi) : `fs_browse` liste un dossier (des dossiers seulement, les cachés laissés, 500 au plus et le reste compté, un chemin absolu) : dépôt et branche (lue dans `.git/HEAD`, un worktree compris), déjà un projet, la place du disque (`statvfs`, `GetDiskFreeSpaceExW`) ; il s'ouvre sur `~/projets` (ou `projects`, `dev`, `src`, `code`). `clone_repo` clone une adresse https ou ssh vérifiée comme celles d'une équipe (`escouade_team::catalog::address`) par le git du serveur (`team_projects::clone_one`). La fenêtre : `ServerFolders.svelte`, `CloneRepo.svelte` dans « Nouveau projet ».
- **Les fichiers envoyés** : le logo en octets (`set_project_logo_bytes`, vérifié par `projectlogo::checked`) ; les fichiers joints toujours copiés (`file-origin.ts` ne donne aucune origine sur un serveur) ; le presse-papiers du poste (`local('clipboard_image')`).
- **Les fichiers reçus** (S12) : `sent_file_bytes`, `agent_local_bytes` (servis, 512 Mo au plus) ; sur le poste `received_save` (`servers::received`) : `Téléchargements/Escouade/<espace>`, le type lu dans les octets (un exécutable PE, ELF ou Mach-O, un `#!` : un programme ; une image ou un PDF gardent leur extension), un nom de programme ou de script jamais ouvert, la copie jamais exécutable et marquée `Zone.Identifier` (zone 3) sous Windows, `received_show` ne rouvre qu'une copie de ce dossier.
- **Les ports relayés** : `server_relay` lance une redirection de plus (`ssh -N -L 127.0.0.1:<poste>:127.0.0.1:<serveur>`, les options sûres du tunnel), le même port s'il est libre (`same` l'exige, pour le retour d'une connexion), arrêtée en quittant le serveur. **Pas dans la connexion de l'API** comme l'écrivait « Le tunnel : SSH d'abord » : une redirection SSH de plus ne demande rien de nouveau au serveur et porte tout TCP (la WebSocket du rechargement à chaud comprise) ; un tunnel sans SSH (WireGuard, le téléphone) demandera ce relai dans l'API. La fenêtre réécrit l'adresse de bouclage du serveur (`onThisComputer`) dans `openUrl` et la page d'un lancement.
- **Les notifications** : `HostEvent::Notify` porte un `id` ; l'hôte sans fenêtre garde l'action de ses 64 dernières (`Host::clicked`, `host_notification_click`). La fenêtre rend chaque événement de l'hôte par `server_alert` sur le poste (pas de clignotement ni de notification si la fenêtre est regardée), le titre « <espace> · <titre> » ; un `open` n'est jamais suivi. Le `welcome` d'une session reprise porte `missed` (`Hub::emitted`, `Sessions::note_seen`) : « Reconnecté à Travail · 12 événements rattrapés ».
- **La voix** : ses commandes étaient déjà du poste ; ses réglages le sont maintenant aussi sur un serveur (`local_voice_get`, `local_voice_set`, `withPosteVoice`).
- **La connexion d'un compte** (S13, `ServerSignIn.svelte`) : l'adresse lue dans la sortie du terminal (`loginLink` : le `redirect_uri` qui vise `localhost`, le serveur local dit avant, un code d'appareil), ouverte au clic, le retour relayé sur le même port. D'après les flux de connexion de chaque harness, sans compte réel connecté :

  | Harness | Son retour | Sur un serveur |
  | --- | --- | --- |
  | Codex | `localhost:1455` (`redirect_uri`) | Relayé |
  | Gemini CLI, Antigravity CLI | `127.0.0.1:<port>` (`redirect_uri`) | Relayé |
  | Claude Code | `localhost` quand son navigateur s'ouvre, sinon une page de secours qui affiche un code | Le code à coller |
  | Copilot CLI | Code d'appareil de GitHub | Le code tapé sur la page |
  | Cursor CLI | La page, le CLI attend le lien du compte | La page suffit (ou la clé) |
  | OpenCode | Selon le fournisseur | Selon le fournisseur |
  | Mistral Vibe | Une clé | La clé, en fichier sur le serveur |

  L'essai réel (un harness connecté sur le VPS d'essai, le navigateur sur le poste) reste à faire avec l'utilisateur.
- **Les secrets** : `SecretsOnServer.svelte` (« Gardée dans un fichier sur Travail ») dans la fenêtre d'un compte à clé, les services connectés et les secrets des plugins.
- **« Afficher dans l'Explorateur »** : `openProjectFolder` ouvre le panneau Fichiers sur un serveur ; `openPath` refuse un chemin du serveur ; les boutons des dossiers des données sont cachés.
- **Les essais** : Rust (`server_moves_tests` : la liste des dossiers, ses bornes, le clone et ses refus, le logo en octets, les fichiers reçus et leur type, le clic d'une notification, les événements manqués ; `servers_tests` : un port relayé, le même port ou rien) ; Vitest (`server-moves.test.ts`, `servers/moves.test.ts`) ; e2e (`server-moves.spec.ts`, sur `escouade-server` derrière le faux `ssh`, aux deux tailles : un projet dans un dossier du serveur, un fichier joint, un fichier reçu et un script refusé, un port relayé, une notification nommée, la connexion d'un faux `codex login` relayée). Les crochets des e2e, en build de développement seulement : `ESCOUADE_BROWSE_HOME`, `ESCOUADE_DOWNLOADS_DIR`, `ESCOUADE_OPEN_LOG`, `ESCOUADE_ALERT_LOG`.
- **Pas encore** : les serveurs de langage de l'éditeur à distance ; un Claude Code du poste qui pilote le serveur MCP du serveur ; les notifications sans contenu d'une stratégie (`servers.contentlessNotifications`, avec les espaces, MS-5).

### La machine d'audit de l'équipe, AU-5 (ESC-614, 2026-11-28) : `escouade-server team audit`

La spec le décrit (« Le serveur d'équipe › L'audit vers un SIEM », *La machine d'audit*). Une machine de l'équipe (`escouade-server team pair`, OE-1) émet l'audit nommé de l'équipe et les faits des postes.

- **`escouade-server team audit`** (ou `team audit on`), avec les options du serveur d'équipe : `--audit-file <chemin>`, `--audit-stdout`, `--audit-syslog tls://hôte:port` (ou `tcp://`), `--audit-syslog-ca <pem>`, `--audit-cef`, et `--server-key server-…:ed25519:…` (ce qu'affiche `escouade-team-server audit-key`, ou son fichier de clés). Ces options ne vont qu'avec `team audit`. La commande écrit `teams/audit-machine.json` du dossier de données ; le serveur qui tourne le lit à son passage suivant (toutes les 15 s, `ESCOUADE_TEAM_AUDIT_EVERY_MS` dans un build de développement) : il écrit « l'audit est allumé » au journal de chaque équipe dont il émet l'audit, puis émet. Elle dit si aucun serveur ne tourne sur le dossier.
- **`team audit off`** : au passage suivant, le dernier point de contrôle part, puis « éteint ». **`team audit status`** : pour chaque équipe, s'il émet, combien d'événements, ce qui attend, le numéro de sa chaîne, les sorties qui ne répondent pas, et les projets qu'il ne suit pas. **`team audit export <dossier>`** : pour chaque équipe, `<équipe>-keys.json` (les clés de `escouade-audit verify --keys`, signées par la machine) et `<équipe>-checkpoints.jsonl` (`--checkpoints`).
- **Ses fichiers**, sous `teams/` : `audit-machine.json` (le réglage de toutes les équipes, ou `audit/<équipe>/config.json` pour une seule, celui de Réglages › Équipe › Audit), `audit-machine-status.json` (ce que chaque équipe a fait au dernier passage), `audit/<équipe>/out/<sortie>/` (les tampons), `audit/<équipe>/keys.json` et `checkpoints.jsonl` (les exports). La clé qui signe ses événements est dans la base chiffrée de l'équipe, jamais en clair.
- **Les commandes de la fenêtre** (`remoteapi/list.rs`, servies à un ordinateur) : `team_audit_machine` (Réglages › Équipe › Audit : allumé, par qui, ce qui sort ; pour l'appareil qui émet, ses sorties et ce qu'il a fait), `team_audit_machine_set` (seul l'appareil qui émet l'audit la règle), `team_audit_exports`, `team_audit_server_key` (un administrateur, ou l'appareil qui émet). Aucun outil du MCP.
- **Les essais** : `server_tests` (la ligne de commande), `teamauditor_tests` (le poste d'administrateur qui émet, rattrape et s'éteint), `crates/escouade-team/tests/machine.rs`, e2e `tests/e2e/team-audit-machine.spec.ts` (un vrai `escouade-server` entré par `team pair`, `team audit --audit-syslog` vers un collecteur de test, `team audit export` puis `escouade-audit verify`).

### La mise à jour automatique du serveur (ESC-702, 2026-11-28)

Demandée le 2026-11-27 pour les bêtas de la 2.3 en mode serveur : « Faudra gérer évidemment l'auto update du binaire serveur ».

- **Où** : `src-tauri/src/server/autoupdate.rs` (`ServerUpdate`, gardé dans `Core::server_update`, posé par `escouade-server` seul) ; `update.rs` en garde les fonctions, sans chemin parallèle : `read_target` (la version, jamais plus ancienne : l'erreur `Older` y devient « rien de plus récent »), `download` (la signature et son nom : l'erreur `SignatureRefused` y devient « jamais retéléchargée d'elle-même »), `install` (les `.old`).
- **Quand** : 2 minutes après le démarrage (les agents repris, les plugins chargés d'abord), puis toutes les 15 minutes : l'app cherche toutes les 5 minutes et le serveur refuse un client d'une autre version, un quart d'heure garde l'écart court pour un JSON de quelques centaines d'octets (l'archive ne se télécharge que neuve). Aussi tout de suite quand un interrupteur change, quand un client plus récent est refusé (son jeton valide seulement), et quand un administrateur le demande. `ESCOUADE_SERVER_UPDATE_EVERY` (secondes) les remplace dans un build de développement ; un build de développement sans `ESCOUADE_SERVER_UPDATE_URL` ne cherche rien de lui-même (comme l'app, ESC-543).
- **Son canal et son interrupteur** sont les réglages du serveur, ceux de l'app : `autoUpdate` (allumé par défaut, comme l'app) et `betaUpdates` (éteint par défaut). Les stratégies du poste et d'une équipe les bornent comme pour l'app (`updates.automatic` à `false`, `updates.channel` à `stable` : `autoupdate::choice_of`). `install.sh --version X.Y.Z-beta.N` et `escouade-server update --beta` mettent le canal bêta ; `escouade-server config [automatic on|off] [channel stable|beta]` les change : le serveur qui tourne les prend lui-même (`server-config.json`, réponse dans `server-config.answer.json`, par `Core::save_settings` et ses stratégies), sinon le fichier est écrit après le contrôle des stratégies du poste. Un client les change dans Réglages › Général de l'espace.
- **Ce qu'il fait** d'une version de son canal plus récente que lui : sous systemd sous Linux, l'automatique allumé, il la télécharge, vérifie sa signature, la pose (`Ready`), puis attend le repos (`updates::busy`, comme le redémarrage de l'app) ; au repos, il écrit `server-update.json` (`from`, `to`), s'arrête comme à SIGTERM et systemd (`Restart=always`) le relance. Au démarrage suivant, il le lit : « started again at X (from Y) », ou, s'il est toujours à son ancienne version, « did not take » et la version n'est plus essayée d'elle-même (pas de boucle de redémarrages). L'automatique éteint, sans systemd ou hors de Linux : il dit la version et `escouade-server update --to X`, ne change rien. **Dans l'image**, jamais rien : « a new image exists » et `docker pull …:X && docker compose up -d`.
- **Son état** (`autoupdate::State` : version, phase, version trouvée, automatique, canal, image, ce qu'il pose, commande, erreur, raison d'attendre) va dans `server-status.json` (`update`) et aux clients.
- **Le journal** dit chaque version trouvée, vérifiée, posée, l'attente du repos et sa raison, l'arrêt et le redémarrage, et chaque refus avec sa raison (une fois par version).
- **Le client** : sur le refus `version` quand c'est le serveur à mettre à jour, l'espace (`ServerScreen`, `UpdateServer.svelte`) dit les deux versions et offre « Mettre à jour le serveur » ; après une confirmation qui dit ce qui suit, le poste ouvre une connexion (`server_update_ask`, du poste seulement) et envoie, **à la place de la poignée de main**, `{ t: 'updateServer', token, version }` : le serveur ne le prend que d'un jeton d'appareil de la portée `computer` (un téléphone est refusé avec `scope`, un jeton inconnu avec `token`), sous les stratégies (`servers.remoteApi`), et répond `updateAsked` (`to`) ou un refus `update` qui dit pourquoi (dans l'image, sans systemd, une version plus ancienne). L'erreur se dit une fois, avec le bouton pour réessayer, jamais en boucle ; demandée, la fenêtre retente la connexion toutes les 30 s. Dans l'image, l'écran donne la commande `docker pull` à copier, sans bouton. Connecté, Réglages › Général d'un serveur montre ses mises à jour (`ServerUpdates.svelte` : `server_update_state`, `server_update_start`, servies à un poste seulement, vérifiées encore par `computer_caller`) à la place de celles du poste, et ses deux interrupteurs.
- **Le certificat du serveur** (EX-0, ESC-872, `docs/TEAM-MULTI.md` §4.5) : servi hors de la boucle locale sans proxy ni certificat donné, l'API est en https par le certificat propre du serveur (`server/cert.rs`). `/.well-known/escouade` y est lu sans session. À la place de la poignée de main, `{ t: 'rotateCertificate', token }` d'un jeton de la portée `computer` (un téléphone : `scope` ; un jeton inconnu : `token` ; un serveur sans certificat propre : `unavailable`) le renouvelle par une rotation que signe l'ancienne clé, et répond `certificateRotated` (`old`, `new` : les empreintes), puis ferme.
- **Le téléphone** : rien. Il n'a pas accès à ces commandes (portée `phone`) ; la boîte « À toi » d'un administrateur ne dit pas une version du serveur : le poste la voit dans l'espace.

### La prise d'un serveur neuf sans console, EX-2 (ESC-874, 2026-12-11)

La conception est `docs/TEAM-MULTI.md` §5 (P4 et P5) et §4.5 (les preuves de l'empreinte) ; la page de spec « Prendre la main sur un serveur neuf ». Le premier appareil d'un escouade-server n'a plus besoin de `escouade-server pair` : `pair` reste dans la ligne de commande, pour qui le veut.

- **Le serveur** (`remoteapi/claim.rs`, `RemoteApi::claim_asked`, `server::claim_of`) : `--owner` ou `ESCOUADE_OWNER` (`escouade-owner:ed25519:<base64url>`, la clé publique d'un poste, pas un secret) ; une valeur illisible refuse de démarrer. Sans elle, un **code de prise** de 10 lettres (50 bits) tiré à chaque démarrage tant qu'aucun appareil n'est appairé, écrit seul sur une ligne du journal avec l'empreinte courte de son certificat propre : `Code de prise : H4NQ-7X2K-PM · AB3D-EF5G-HJ6K-MN7P`. Un essai par minute **et par source** (son adresse, le client d'un proxy déclaré : `Source`, comme l'appairage) ; après cinq faux, plus aucun de cette source pendant 15 minutes (ESC-951 : les essais faux d'un inconnu ne bloquent plus le bon code du propriétaire). Un plafond large pour toutes les sources : au-delà de 100 codes faux en 15 minutes, aucun n'est lu jusqu'à ce que la fenêtre passe ; 512 sources gardées au plus, la plus ancienne oubliée. Son id (`ServerId`) est celui de son certificat propre, sinon `server-id` du dossier, tiré une fois.
- **Le protocole** (un ajout au sens d'ESC-834, le numéro ne monte pas) : à la place de la poignée de main, `{ t: 'claim', version, address, name, key | code, protocol, minProtocol }`. Avec `key`, le serveur répond `claimChallenge` (`challenge`, `server` : son id, `fingerprint` et `mac` sur un certificat propre), le client signe par Ed25519 le message `escouade/claim/v1` · l'adresse · `run` · l'id · le défi · l'empreinte (`-` sans certificat propre), une ligne chacun, et répond `proof`. Puis `paired` (un appareil de la portée `computer` et son jeton, comme un appairage) ou `refused` de code `claim` et de raison `taken` (déjà pris), `owner` (une autre clé), `signature` (une autre adresse, sorte, id, défi ou empreinte : pas de rejeu), `address` (l'adresse n'est pas le `Host` de la requête), `code`, `wait`, `paused`, `way` (une clé sans `ESCOUADE_OWNER`, un code avec), `challenge` ; puis la connexion se ferme. Deux prises à la fois n'en font qu'une (`claiming`).
- **La preuve de l'empreinte** : avec `ESCOUADE_CLAIM_KEY` (32 octets, hexadécimal ou base64), `claimChallenge` porte le HMAC-SHA-256 de l'empreinte sous cette clé (`escouade_cert::proof::claim_mac`) ; le client le vérifie sur le certificat de **cette** connexion avant de signer ou d'épingler, puis oublie la clé. Le code du journal porte l'empreinte courte : le client la compare au certificat présenté avant que le code parte (`servertrust::prove`, `Proof::LogLine`). Sans l'un ni l'autre, l'empreinte collée du journal. L'empreinte signée lie aussi la prise au certificat vu : un relais qui présente un autre certificat ne peut rien rejouer.
- **`/.well-known/escouade`** dit `claimable` (aucun appareil) et, tant qu'il attend, `owner` (la clé inscrite) : « Ajouter un serveur » sait si ce poste est attendu (`ownerMine`).
- **Le client** (`servers/claim.rs`, `Servers::claim`) : la clé du poste (Ed25519, sa graine au trousseau, `server-owner-key`), la clé de prise (`server-claim-key`, tirée au premier affichage des deux lignes, oubliée après la prise qu'elle a prouvée) ; sans trousseau (Linux), le fichier des jetons. La prise passe par la connexion que la reconnaissance a ouverte (https, ou http sur la boucle locale) ; le jeton va au trousseau (`server-token-<id>`), le serveur est gardé dans `servers.json` (`claimed` : son adresse, l'empreinte épinglée). Depuis EX-3, la prise porte `desk` (pas de jeton), le serveur rejoint `servers` avec `https`, et les entrées `claimed` d'avant y passent au premier lancement (voir la section suivante).
- **Les appareils suivants** : le code d'appairage (`remote_pair_code`, `escouade-server pair`) et le QR du téléphone (`QrPayload.fingerprint`) portent l'empreinte courte quand le serveur sert son certificat propre (`remoteapi::server::fingerprint_for`) ; l'app mobile la lit dans le QR et la garde avec l'espace.
- **Le journal** dit chaque prise et par quelle voie, chaque refus et sa raison ; jamais un jeton, une signature ni la clé de prise. Le code de prise y est écrit exprès (P5) : il ne vaut plus rien après la prise.
- **Les tests** : `claim_tests.rs` (la bonne clé, une autre clé, le rejeu sur un autre id, une autre sorte, un autre défi, une autre adresse, un serveur déjà pris, le code et sa minute, le MAC vrai et faux, la ligne d'un autre certificat refusée avant que le code parte, le code d'appairage et le QR qui portent l'empreinte), `remoteapi::claim` (le format de la clé, la signature, le code, la minute et la pause), `AddServer.test.ts`.
- **Les tests** : `server_update_tests.rs` (le minuteur, le canal, l'automatique éteint, le repos seulement, jamais plus ancien, l'image, une signature refusée jamais retéléchargée, la demande d'un administrateur, `config`), `remoteapi_tests` (la demande d'un poste, refusée à un téléphone et à un jeton inconnu), `scripts/server-install-test.sh` (sous systemd : éteint, la version dite ; allumé, posée, relancée par systemd, sans boucle ; une archive changée refusée ; une bêta installée sur le canal bêta), `update-server.test.ts`, `tests/e2e/server-update.spec.ts`.

### Le serveur d'exécution joint en https, EX-3 (ESC-875, 2026-12-12) : l'appareil par défi signé, sans compte SSH sur l'hôte

La conception est `docs/TEAM-MULTI.md` §4.5, §10.2 et §12.5 (étape 1 de la sortie de SSH) ; la page de spec « Se connecter à un serveur », section « Un serveur d'exécution par son adresse https ». SSH n'est pas retiré (EX-6) : les serveurs connus par leur tunnel marchent comme avant.

- **L'appareil d'un poste, par sa clé** (`remoteapi/devices.rs`, `Device.desk`) : la moitié publique de la clé Ed25519 du poste (`escouade-owner:ed25519:…`, celle d'`ESCOUADE_OWNER`), portée `computer`, **sans jeton** (`add_desk`, `keyed`). `claim` et `pair` portent un `desk` facultatif : l'appareil naît de la clé et `paired` rend un jeton vide. `pair` avec `desk` : un code d'un poste seulement, jamais par le tunnel du téléphone, jamais d'une page (`Origin`), jamais avec `key` ni `publicKey`.
- **La preuve** (`RemoteApi::prove`, le même chemin que BC-2) : `prove` porte `address` (l'adresse jointe), et `update` ou `rotate` en plus de `forget`. Le serveur refuse un appareil de clé présenté avec un `Origin`, sans `address`, ou dont l'adresse n'est pas le `Host` de la requête (`claim::same_host`) ; il tire le défi, et vérifie la signature Ed25519 de `escouade/desk-proof/v1` · le but (`connect`, `forget`, `update`, `rotate`) · le défi · l'adresse (minuscules, sans `/` final) · l'empreinte de son certificat propre en hexadécimal (`-` sinon) · l'appareil · la version (`claim::desk_message`), une ligne chacun. Une clé révoquée est refusée avec sa trace. `update` et `rotate` passent ensuite par `update_for` et `rotate_for`, les mêmes que par jeton (un poste seul, la stratégie du serveur).
- **La porte du poste** (`servers/https.rs`, `Door`) : la fenêtre ne change pas. `Servers` tient pour chaque serveur `https` une porte sur `127.0.0.1` à la place du tunnel (`supervise_https`, l'état `Up` dès qu'elle écoute) ; `Link.url` est son adresse et `Link.token` **son secret**, tiré pour ce lancement. La porte n'accepte que le chemin `/remote`, son propre `Host` sur la boucle locale, l'`Origin` de la fenêtre ou aucun, et un premier message dont le jeton est son secret (comparé en temps constant). Elle joint le serveur par `servertrust::reach_why` (EX-0 : public validé, propre épinglé, rotation signée suivie ; refusé ou jamais prouvé : `certificate`, rien n'est envoyé, l'espace passe à `Failed` ; injoignable : `unreachable`, la fenêtre réessaie), ouvre le wss par le proxy du poste, puis traduit le premier message : `hello` → `prove`, `updateServer` → `prove` avec `update`, `unpair` → `prove` avec `forget`, `rotateCertificate` → `prove` avec `rotate`, signe le défi par la graine du trousseau, et relaie le reste dans les deux sens. Un serveur pris avec EX-2 (appareil à jeton) y passe aussi : la porte met son jeton à la place du secret, sur le TLS épinglé.
- **Le poste** (`Servers`) : `Known.https` (`url`, `fingerprint` épinglée, `deviceId` ; `dest` vide). `claim` porte `desk` et garde le serveur dans `servers` ; `pair_https` (« Appairer ce poste », `servers_pair`) prend le code tel que la fenêtre du propriétaire le montre, et l'empreinte courte collée (sans elle et sans épingle, `pair-proof` : rien ne part) ; `open`, `update_server`, `forget` (l'appareil révoqué par la clé, puis `servertrust::forget_pin`) passent par la porte ; `rotate_certificate` (« Renouveler le certificat », `server_rotate_certificate`) demande la rotation par la porte puis suit la chaîne (`servertrust::reach`) et met à jour l'épingle et `https.fingerprint`. `relay` (les ports relayés) est refusé sur un serveur https en le disant : il passe par SSH. Les réglages du poste (son proxy) sont lus à chaque connexion (`set_settings`).
- **L'interface** : `ClaimServer.svelte` (« Ouvrir l'espace » après la prise ; « Appairer ce poste » sur un serveur déjà pris, le code et le certificat du serveur) ; `ServerCertificate.svelte` dans Réglages › Général de l'espace au certificat propre (l'empreinte épinglée, « Renouveler le certificat » confirmé) ; la vue des serveurs montre l'adresse https à la place de l'hôte SSH. `claimed` de la vue est retiré.
- **http** : vers la boucle locale seule (le développement, les tests) ; ailleurs, refusé avant toute requête (EX-0, `servertrust`).
- **Le protocole** : des champs facultatifs, un ajout au sens d'ESC-834 (le numéro ne monte pas ; la forme réécrite par `ESCOUADE_PROTOCOL_SHAPE="additive:…"`).
- **Le téléphone** : rien ne change ici. L'app joint le serveur par son tunnel WireGuard, dont les clés viennent du QR : le TLS n'y a pas lieu, et l'empreinte courte du QR (EX-2) est déjà gardée avec l'espace.
- **Les essais** : `ESCOUADE_SERVER_TEST_OWN_TLS=1` (une construction de développement seulement) fait servir au serveur son propre certificat sur la boucle locale, comme sur un hôte, sans écouter ailleurs.
- **Les tests** : `https_tests.rs` (la prise par https puis la fenêtre par la porte, le relais, le secret de la porte et une page refusés ; sans clé, une autre clé, sans adresse, une clé révoquée et sa trace ; un certificat changé sans signature refusé sans rien envoyer ; « Renouveler le certificat » suivi ; l'appairage d'un deuxième poste par le code et l'empreinte courte, puis « Retirer » ; un serveur pris avec EX-2 qui rejoint les serveurs et s'ouvre ; http hors de la boucle locale refusé), `servers_tests.rs` (le tunnel SSH, inchangé), `AddServer.test.ts`, `tests/e2e/add-server-https.spec.ts` (un serveur ajouté par https, pris, ouvert).

### Installer un serveur sur Coolify, EX-4 (ESC-878, 2026-12-16) : les deux sortes, par l'API, sans console

La conception est `docs/TEAM-MULTI.md` §4.5, §5 (P3) et §13 ; l'écran, `docs/SERVER-UX.md` §2 ter ; la page de spec « Prendre la main sur un serveur neuf ».

- **Le client** (`src-tauri/src/servers/coolify.rs`) parle à l'API v4 (`/api/v1`), par le proxy et les autorités des réglages, en https seul (http vers la boucle locale, pour les essais), sans suivre de redirection. Le jeton doit avoir `read`, `write` et `deploy` ; `read:sensitive` en plus pour lire le journal d'un déploiement raté.
- **Ce qu'il demande**, dans l'ordre : `GET /servers` (la machine ; à choisir s'il y en a plusieurs), `GET` puis `POST /projects`, `POST /services` (le Compose, le domaine, sans démarrer), `PATCH /services/<id>/envs/bulk` (`ESCOUADE_OWNER`, et `ESCOUADE_CLAIM_KEY` verrouillée : Coolify ne la montre plus), `POST /services/<id>/start`, puis `GET /services/<id>` toutes les 2 s. Escouade ne supprime rien sur Coolify.
- **Les étapes** (`servers/install.rs`) : *créée* (ressource, variables, démarrage demandé) ; *téléchargée* et *démarrée*, lues du statut (`starting` couvre le téléchargement de l'image) ; *joignable* quand `/.well-known/escouade` répond la bonne sorte à l'adresse ; *prise*. Le statut de Coolify peut retarder : un serveur joignable passe les étapes d'avant.
- **Les échecs** : un conteneur qui redémarre sans cesse pendant 30 s, ou arrêté pendant 90 s, est un déploiement raté ; un serveur démarré que ce poste ne joint pas en 5 min est dit injoignable (pare-feu, DNS, certificat public pas encore là). Le journal montré : ses 40 dernières lignes, 4 Kio au plus, sans le jeton, la clé de prise, ni rien qui ressemble à un secret.
- **La prise** est celle d'EX-2 et de MT-2 : le MAC de `ESCOUADE_CLAIM_KEY` prouve le certificat propre avant d'épingler et de signer ; avec un domaine, le certificat public est validé et rien n'est épinglé. Une clé de prise fausse : `claim-mac`, rien de signé. La clé de prise est oubliée une fois le serveur pris.
- **Ce qui est gardé** : le jeton au trousseau (`server-coolify-token`, lié à l'origine pour laquelle il a été tapé ; sans trousseau, le fichier des jetons, lisible de son propriétaire seul) ; dans `servers.json`, l'adresse de Coolify, le projet et la ressource créée tant qu'elle n'est pas prise, pour que « Réessayer » la reprenne sans en créer une autre. Aucun secret dans l'état rendu à la fenêtre ni dans le journal.
- **La stratégie** `servers.allowed` est lue sur l'adresse du serveur avant toute création.
- **Les tests** : `install_tests.rs` contre le faux Coolify `tests/fixtures/fake-coolify.mjs` et de vrais serveurs (les deux sortes, avec et sans domaine, chaque erreur, la clé de prise fausse puis bonne, la recherche des secrets dans l'état, les fichiers et le journal, le Compose comparé aux exemples du dépôt) ; `InstallServer.test.ts` ; `tests/e2e/install-server.spec.ts` (installer, prendre, ouvrir). Aucun Coolify réel dans les tests.

### Le serveur d'exécution dans un conteneur de Coolify, EX-5 (ESC-877, 2026-12-12) : chaque ligne « exécution » de §13 vérifiée

La conception est `docs/TEAM-MULTI.md` §13 (ce qui passe encore par la console), §4.5 (le certificat propre dans `/data`) et §12.5. L'image d'`escouade-server` a été construite sur ce poste et lancée comme la lance `deploy/coolify/docker-compose.yml` : un volume sur `/data`, la racine en lecture seule, `/tmp` en mémoire, aucune capacité, `no-new-privileges`, le `sysctl` des ports bas, 4 Go et 2 048 process, `ESCOUADE_SERVER_LISTEN=0.0.0.0`, `ESCOUADE_SERVER_PLATFORM=coolify`. Deux façons :

1. **Sans domaine** : l'API publiée sur `127.0.0.1` de l'hôte, en https par le certificat propre du serveur ;
2. **Derrière un proxy** : `ESCOUADE_SERVER_BEHIND_PROXY=1` sur un réseau à lui, un Caddy devant en TLS (`tls internal`, à la place du Traefik de Coolify et de son domaine), l'API jointe par lui seul.

Tout se fait depuis l'hôte comme le fait Escouade, jamais par une console : `scripts/server-coolify-check.sh <image> [<port>]` (Podman par défaut, `DOCKER=docker` sinon) et son client `scripts/server-coolify-client.mjs` (Node 24 : la sonde, l'empreinte comparée à la main avant tout envoi, la prise signée, les commandes de l'API). Les clés sont fictives ; le script retire ses conteneurs, ses volumes et son réseau. Le binaire lui-même, sur un dossier vide, est essayé par le test d'intégration `src-tauri/tests/server_binary.rs` (certificat, ligne du journal, prise par `ESCOUADE_OWNER` puis par le code du journal, redémarrage).

**Construire l'image ici** (une construction de développement, sans la page du navigateur) :

```sh
# dans WSL (Ubuntu), les fichiers suivis du worktree copiés dans /var/tmp/esc877
CARGO_BUILD_JOBS=2 cargo build --package escouade --bin escouade-server --no-default-features
ESCOUADE_NO_WEB_PAGE=1 sh scripts/server-package.sh src-tauri/target/debug/escouade-server 2.3.0 x64 <dist> <la graine des plugins>
# sous Windows, le dossier <dist> avec deploy/Dockerfile ; --format docker garde le HEALTHCHECK sous Podman
podman build --format docker -f Dockerfile --build-arg VERSION=2.3.0 -t localhost/escouade-server:esc877 .
MSYS_NO_PATHCONV=1 sh scripts/server-coolify-check.sh localhost/escouade-server:esc877 <port>
```

| Ligne de §13 (exécution) | Vérifié | Comment |
| --- | --- | --- |
| certificat propre : génération | oui | `/data/.escouade/tls/cert.pem` tiré au premier démarrage, `key.pem` en 600 ; le https servi présente ce certificat ; le journal dit son empreinte entière et courte (comparée à celle que calcule le client) |
| certificat propre : gardé | oui | redémarré comme un redéploiement de Coolify (`restart`, même volume) : la même empreinte ; le test d'intégration le vérifie aussi sur le binaire |
| certificat propre : rotation (« Renouveler le certificat », Réglages › Général de l'espace) | oui | `rotateCertificate` par le premier appareil : une nouvelle empreinte servie, la déclaration publiée dans `/.well-known/escouade` (`rotations`), gardée après le redémarrage |
| `pair` (premier appareil) → la prise | oui | `ESCOUADE_OWNER` (une clé fictive) : `/.well-known/escouade` dit `claimable` et le propriétaire ; l'empreinte comparée au journal avant tout envoi, le défi signé, le jeton jamais au journal ; reprendre un serveur pris : refusé. Sans `ESCOUADE_OWNER`, la ligne « Code de prise : … · <empreinte courte> » prend le serveur (test d'intégration). Derrière le proxy : la même prise, sans empreinte à épingler (`tls: public`) |
| `pair`, `pair --qr`, `devices`, `devices revoke` → Réglages › Appareils | oui | `remote_devices` liste l'appareil ; `remote_pair_code` donne un code qui porte l'empreinte courte ; un deuxième poste s'appaire par ce code, puis `remote_device_revoke` le retire et il ne se connecte plus. Le QR (`phone_pair_qr`) demande le tunnel du téléphone allumé : vérifié par `claim_tests.rs` |
| `update`, `config` → Réglages › Général | oui | `server_overview` dit `platform: coolify` (Escouade montre alors le bouton de Coolify), `server_logs` rend la fin du journal, `server_update_state` répond ; `escouade-server update` refuse dans l'image |
| sauvegarde, restauration → Réglages › Général | en partie | `server_backup_start` ouvre l'archive ; la restauration sur un serveur neuf reste vérifiée par `restore_tests.rs` (ESC-78) |
| `phone …` → Réglages › Téléphone | en partie | `phone_status` répond ; allumer le tunnel WireGuard demande un port UDP publié et un vrai téléphone (à l'utilisateur) |
| `connector pair`, `connectors`, `connectors remove` → Réglages › Réseau privé | en partie | avec `ESCOUADE_SERVER_CONNECTOR_LISTEN=0.0.0.0:8443` : l'entrée s'ouvre, `private_network_pair` fait un code ; un vrai connecteur chez un client reste à l'utilisateur (l'e2e `private-network.spec.ts` le fait avec le connecteur de test) |
| `gate-hosts` → Réglages › Réseau privé | **corrigé** | il manquait : Réglages de l'espace › Réseau privé montre maintenant, en lecture, « Les noms en boucle locale » (les lignes `extra_hosts`, « Copier », allumés ou non). Dans le conteneur, une liste de projet écrite avec `nexus.acme.internal` : `private_network_status.extraHosts` rend la même ligne qu'`escouade-server gate-hosts` (`nexus.acme.internal:127.77.58.106`) |
| `team pair` | noté | `server_team_overseer` répond dans le conteneur ; l'appairage à une équipe demande un serveur d'équipe et un administrateur (ESC-34, ses tests) : à l'utilisateur |
| `team overseer`, `team audit` | noté | idem : l'état répond, le reste demande une équipe (ESC-34, AU-5) |
| le compte SSH du tunnel (`useradd…`) | oui (disparu) | rien n'est fait sur l'hôte : la prise, les appareils, l'agent et la rotation passent par https seul |
| `health`, `status`, `via` | oui | le `HEALTHCHECK` de l'image (`escouade-server health`) passe au démarrage et après le redémarrage ; `via` sert la porte (ci-dessous) |
| (ticket) un agent lancé | oui | un projet sur `/data/projects/demo` (un dépôt Git du volume), un agent et un message : le faux `claude` du volume démarre (ses comptes dans `settings.json`) |
| (ticket) un worktree et Git | oui | l'agent tourne dans `/data/projects/demo/.claude/worktrees/…`, `git worktree list` en compte deux ; `core.sshCommand` du worktree passe par `escouade-server via` |
| (ticket) les harness présents | oui | la graine des plugins de l'image chargée (`dev.escouade.claude-code` précompilé au démarrage), `engines` trouve le `claude` du volume. Installer un vrai harness (« Installer », réseau) et s'y connecter demandent un compte : à l'utilisateur (`server-image-test.sh --harness` installe Claude Code sans compte) |
| (ticket) la passerelle des hôtes privés | oui | `ESCOUADE_SERVER_GATE=1` : la porte tourne (`private_network_status.gate`), le `HTTPS_PROXY` de l'agent est la sienne |

**Ce qui reste à l'utilisateur** : un vrai Coolify (Traefik, son domaine, Let's Encrypt : EX-4 l'essaie), un vrai compte de harness, un connecteur chez un client, le téléphone par son tunnel, une équipe pour `team pair`, `team overseer` et `team audit`.

**Les pièges du poste** : Podman ignore `HEALTHCHECK` au format OCI (`--format docker`) ; sous Git Bash, `MSYS_NO_PATHCONV=1` pour Podman et WSL, et le chemin du client passé par `cygpath -m` ; le certificat de Caddy (`tls internal`) n'a pas de sujet ; la ligne du faux `claude` qui compte est celle du projet, pas celle de sa mise à jour.

### Le retrait de SSH, EX-6 (ESC-876, 2026-12-13) : un serveur se joint par son adresse https seule

La conception vient de [`TEAM-MULTI.md`](TEAM-MULTI.md) (§ 4.1 à 4.4, § 12.4, § 12.5, § 13, § 15 EX-6).

- **Retirés** : le tunnel `ssh -L` (`servers/tunnel.rs`), la lecture de `~/.ssh/config` (`servers/sshconfig.rs`), l'appairage et le lancement par SSH (`PAIR_COMMAND`, `STATUS_COMMAND`, les commandes `server_attempt`, `server_code_over_ssh`, `server_pair`, `server_cancel`, `server_relays`, `servers_ssh_hosts`), le dialogue « Se connecter à un serveur » (`ConnectServerModal.svelte`) et ses textes, le faux `ssh` des e2e (`tests/fixtures/fake-ssh.mjs`, `tests/fixtures/ssh-config`). La politique `servers.allowed` se lit sur l'hôte de l'adresse (`Locks::check_run_server`).
- **Un état d'avant** : `servers.json` se lit sans erreur (un champ d'avant, `dest`, `remotePort`, `socket`, un état retiré comme `hostKey` ou `unreachable`, est lu puis ignoré ; `dest` est gardé pour montrer l'ancienne adresse). Un serveur sans adresse https n'est jamais joint : son état est `addAgain` (« Ce serveur était joint par SSH, qui n'est plus pris en charge. Rajoute-le par son adresse https. »), avec « Ajouter un serveur » d'un clic, et « Retirer » l'oublie sur ce poste seul (rien ne le joint).
- **Les ports d'un serveur** : `server_relay` refuse toujours (« Les ports d'un serveur joint par son adresse https ne se relaient pas encore jusqu'à ce poste. ») ; un serveur de test d'un agent et le retour d'une connexion de compte sur `localhost` attendent un relais par la porte.
- **Les textes qui disaient de lancer `escouade-server`** (un code qui n'attend pas ou a expiré, un téléphone qui ne crée pas d'appareil, la page du navigateur, l'app du téléphone, un appareil révoqué, un serveur retiré sans révocation) disent le geste de l'app : « Crée un code dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Créer un code ». »
- **Restent** : les clés SSH de Git (ESC-4, ESC-10), la porte des hôtes privés (`--connector-listen`, § 12.4), le refus d'une forme SSH dans « Ajouter un serveur » (EX-1), la ligne `ssh -L` à copier de la page du navigateur (BC-3), l'option `--socket` du serveur (son client est un proxy de la même machine).
- **Les essais** : Rust (`servers_tests` : un `servers.json` d'avant lu, son serveur à rajouter, jamais joint, oublié ; les messages d'appairage en français et en anglais ; `remoteapi_protocol_tests` : une commande `desk` retirée ne casse pas le protocole), Vitest (le message et le bouton, chaque message réécrit en français et en anglais), e2e (`server-connect.spec.ts` et les autres specs du serveur : `escouade-server` sur la boucle locale par son adresse `http://127.0.0.1:<port>`, derrière un relais du test que `cut()` ferme ; un état d'avant avec un serveur SSH).

### L'Overseer d'équipe sur la machine, OE-3 (ESC-613, 2026-11-28) : `escouade-server team overseer`

La conception est `docs/TEAM-OVERSEER.md` (§3 à §6), la page de spec « L'Overseer d'équipe ».

- **La commande** : `escouade-server team overseer [on|off|status] [--model MODÈLE] [--engine HARNESS]`. `team overseer` (ou `on`) l'allume dans le réglage de la machine, `teams/overseer.json` du dossier (son harness, Claude Code par défaut ; son modèle, Haiku par défaut ; des consignes d'administrateurs, lues à côté de celles du fil d'OE-4) ; `off` l'éteint ; `status` lit `teams/overseer.status.json`, que le serveur réécrit à chaque passe (toutes les 5 s) : pour chaque équipe, s'il tourne ici (bail tenu, ses projets, ses lancements, ses propositions en attente), s'il attend (« En attente : l'Overseer d'équipe tourne sur la machine build-2 »), ou pourquoi il ne tourne pas (éteint, pas une machine de l'équipe). Le serveur qui tourne relit le réglage à chaque passe ; pas de commande nouvelle dans `remoteapi/list.rs`.
- **Où il tourne** : dans le cœur sans fenêtre (`teamoverseer_core`, compilé sans la feature `desktop`), seulement sur une machine en mode serveur (`Core::team_machine`), pour une équipe où l'appareil est sous le rôle de service (OE-1), et seulement sous le bail `overseer` d'OE-2 : sans lui, son agent s'arrête entre deux tours et il ne lance rien. Le bail rendu (`off`, l'arrêt), l'autre machine le prend à sa passe suivante.
- **Son agent** : un par équipe, hors de tout projet (`team-overseer`), sur les comptes de harness de la machine (`account_for_new` : le premier utilisable, la bascule à la limite), jamais celui d'un membre ; le mode `default`, jamais `bypassPermissions` ; il ne lit que les dossiers des projets de sa portée et de leur spec ; ses outils MCP ne voient que ces projets (`Sight::Team`) ; il n'écrit aucun fichier et ne lance aucune commande.
- **Ce qu'il lance seul** : les tickets confiés à la machine (« Confier à la machine de l'équipe » sur la carte, ou « À faire » là où la machine prend « À faire »), trois au plus à la fois ; un texte écrit par un autre membre ne part que si la règle `handoff.machineTakes` de l'équipe le permet (un administrateur par défaut). **Ce qu'il propose** (l'outil `team_propose`, et de lui-même pour un ticket interrompu) va dans la boîte « À toi » du membre ou des administrateurs, sous le jeton du bail ; la réponse est un champ que seul ce membre écrit.
- **Les essais** : `teamoverseer_tests`, `teamoverseer_core_tests` (deux machines, un administrateur, un membre, le vrai serveur d'équipe), `server_tests` (la ligne de commande), `crates/escouade-team/tests/leases.rs` (les propositions sous le bail), `TeamProposal.test.ts`, `tests/e2e/team-overseer.spec.ts` (la fenêtre joue la machine par `ESCOUADE_TEAM_MACHINE=1` ; les prises y durent 6 s par `ESCOUADE_TEAM_TEST_CLAIM_LEASE_S` du serveur d'équipe, en build de développement seulement).

### Les bornes de l'Overseer d'équipe, OE-5 (ESC-616, 2026-11-28)

- **Les pièces** : `teamoverseer_bounds.rs` (pur : `Bounds::of(locks)` lit les clés `overseer.*` dans les verrous de l'équipe, `stop_of` dit pourquoi il est arrêté, les textes) ; `teamoverseer_limits.rs` (enfant de `teamoverseer_core` : `team_overseer_halt`, `team_overseer_back`, `team_overseer_holds`, `team_overseer_refusal` lu par `team_gate`, `team_overseer_settle_breakers` appelé par `settle_breakers`).
- **Les clés `overseer.*`** sont dans la liste unique des stratégies (`escouade_policy::list`, catégorie Serveurs) : ADMX, profils et page du site régénérés par `cargo run -p escouade-policy --example generate`.
- **Le coupe-circuit** : `What::Overseer` (`escouade-team::breaker`) devient `Locks::overseer_halt` ; posé pour un projet, il reste à part (`scoped`) et ne vaut que dans `for_project`.
- **Les coûts** : sur une machine de l'équipe, les totaux portent toujours son membre ; la session de l'Overseer va sous le tableau `overseer` (`COST_BOARD`) ; l'écran des coûts reçoit `machines`.
- **`escouade-server team overseer stop`** pose `stopped` dans `teams/overseer.json` ; `on` l'enlève.

### Le fil de l'équipe et l'écran « Overseer d'équipe », OE-4 (ESC-615, 2026-12-03)

La conception est `docs/TEAM-OVERSEER.md` (§6), la page de spec « L'Overseer d'équipe » (« Le fil de l'équipe et son écran »).

- **Le flux** : `escouade/threads`, un flux de l'équipe de plus (`TEAM_STREAMS` d'`escouade-team-server`, ouvert aux appareils de l'équipe, une machine comprise) ; `escouade_team::thread` l'écrit et le lit. Chaque entrée est scellée par la clé de l'équipe de l'époque et signée par l'appareil qui l'écrit ; à la lecture, chaque poste vérifie la signature, le rôle de l'auteur à l'époque (`Writer` : une personne dit, annule et retire ; un administrateur seul active ; une machine répond, agit, consigne, dit son état) et la forme (`check`). Une entrée forgée ou d'un auteur sans droit est refusée et comptée ; un appareil qui n'est plus dans l'équipe garde ses messages, marqués `revoked`, auxquels personne n'obéit. Les écritures de la machine passent par `write_leased`, sous le jeton du bail (`stale_token` sinon).
- **Sur la machine** (`teamoverseer_thread.rs`, enfant de `teamoverseer_core`) : à chaque passe, le dernier `Switch` d'un administrateur l'allume sur cette machine ou l'éteint (il prime sur `teams/overseer.json`) ; tenant le bail, elle dit « tourne sur build-1 » au fil (à la prise, puis toutes les 10 min) et « s'est arrêté » en le rendant ; chaque nouveau message d'une personne la réveille, seul, marqué « [Message de Bob Durand · membre · m-3 · tapé] » ; la fin du tour va au fil en réponse, chaque appel d'outil y devient une action (`a-N`, ce qui s'en annule et jusqu'à quand) ; un `Undo` est fait pour l'auteur de la demande ou un administrateur, sinon refusé et dit.
- **Les consignes du fil** : `add_directive`, `list_directives` et `revoke_directive` de l'Overseer d'équipe y vont (`mcp/overseer.rs`, `team_*`) : `check_source` sur les 20 derniers messages du fil, l'auteur administrateur à l'époque du message et au registre maintenant, la consigne écrite au fil sous le jeton (`c-N`) ; `teamoverseer::gate` lit ces consignes à côté de celles du réglage, et vérifie à l'action que l'auteur l'est encore. `undo_action` est refusé à l'Overseer d'équipe : l'annulation est un geste d'une personne dans le fil.
- **Les commandes de la fenêtre** (`teams_thread.rs`, `remoteapi/list.rs`) : `team_overseer_thread`, `team_overseer_say`, `team_overseer_undo`, `team_overseer_withdraw`, `team_overseer_retry`, servies au téléphone ; `team_overseer_switch` (un administrateur, une machine de l'équipe), servie à un ordinateur. Chaque message est signé par l'appareil du cœur qui sert la fenêtre ; le nom qu'il porte est celui de la personne dans l'équipe (`signer_name`). Aucun outil MCP n'écrit au fil au nom d'un membre.
- **L'écran** : `TeamOverseer.svelte` (étape `overseer` de la fenêtre des équipes, bouton « Overseer d'équipe » de la carte), relu toutes les 3 s.
- **Les essais** : `crates/escouade-team/tests/thread.rs` (SQLite et PostgreSQL : signé, forgé par le serveur, rôle sans droit, appareil retiré, jeton dépassé, consignes), `teams_thread_tests` (l'écran), `teamoverseer_thread_tests` (le vrai serveur d'équipe, deux administrateurs, un membre, une machine : activer, réveil et réponse, consigne d'un membre refusée, texte d'un ticket sans effet, consigne d'un administrateur puis refusée à l'action une fois membre, « Annuler » par qui peut, éteindre), Vitest (`TeamOverseer.test.ts`), l'e2e `team-overseer-thread.spec.ts` (deux clients et un vrai `escouade-server` appairé par `team pair`).

### Le client navigateur (BC-1 à BC-9) : où est quoi

`escouade-server --browser` sert l'interface d'Escouade à un navigateur : un troisième poste, sans Escouade installé. L'étude est [`BROWSER-CLIENT-STUDY.md`](BROWSER-CLIENT-STUDY.md) (ESC-655, choix B1 à B4 tranchés (a), décisions 355 à 358) ; la spec le réunit dans « Escouade à distance › Le client navigateur » (BC-8), le site dans la page « Le client navigateur » (`website/content/docs/{fr,en}/browser-client.md`, liée depuis « Mode serveur »). Chaque ticket a sa section ci-dessous ou plus haut.

| Ticket | Ce qu'il a fait | Où |
| --- | --- | --- |
| BC-1 (ESC-704) | La page servie : la build sans Tauri, embarquée dans `escouade-server` seul, ses en-têtes (CSP de la fenêtre et son nonce), ses origines (`http://<Host>` de la boucle, `https://<allow-host>`), `--browser` | `vite.web.config.ts`, `src/web/tauri-refused.ts`, `crates/escouade-web`, `remoteapi/page.rs`, `remoteapi/server.rs` (`guard`, `page_origin`) |
| BC-2 (ESC-711) | L'appareil du navigateur : une clé ECDSA P-256 non extractible, l'appairage par clé publique, le défi signé lié à l'origine, « Oublier ce serveur », la façade `poste` | `remoteapi/proof.rs`, `src/lib/browser-client.svelte.ts`, `src/lib/poste/`, `src/components/browser/` |
| BC-3 (ESC-714) | Ce qui change de machine dans la page : fichiers joints et reçus, notifications, liens, presse-papiers, « Nouveau projet », ce qui manque dit | `src/lib/poste/` (`received.ts`, `alerts.ts`, `tunnel.svelte.ts`), `BrowserMissing.svelte`, `BrowserTunnel.svelte` |
| BC-4 (ESC-715) | La vue Plugins et le store dans la page, « Depuis un dossier » par un dossier du serveur | `src/lib/plugins-view.svelte.ts` (`coreElsewhere`) |
| BC-5 (ESC-706) | La socket Unix, par défaut pour le service d'`install.sh` ; le client de bureau qui la lit par SSH | `server/socket.rs`, `servers::tunnel`, `deploy/install.sh` |
| BC-6 (ESC-707) | systemd ne relance pas un serveur qui ne peut pas démarrer ; `install.sh --browser`, `--no-browser`, `--archive` | `server::exit_code`, `deploy/install.sh` |
| BC-7 (ESC-717) | L'e2e du navigateur, Chromium et Firefox, aux trois tailles, et son job de CI | `playwright.browser.config.ts`, `tests/browser/` |
| BC-8 (ESC-719) | La documentation : la page du site (fr, en), la page de spec, ce résumé | `website/content/docs/{fr,en}/browser-client.md`, `.escouade/spec/a-distance/client-navigateur.md` |
| BC-9 (ESC-720) | La revue de sécurité du client navigateur avant la bêta (rapport privé, correctifs en tickets) | en cours au 2026-12-05 |

**Reste** : un relais des ports dans l'API (pour le navigateur et le téléphone), la voix dans le navigateur, « Mettre à jour le serveur » depuis la page (son `updateServer` demande un jeton), et les constats de BC-9.

### Le client navigateur, BC-1 (ESC-704, 2026-11-28) : la page servie par `escouade-server --browser`

L'étude est [`BROWSER-CLIENT-STUDY.md`](BROWSER-CLIENT-STUDY.md) (ESC-655) ; la spec le décrit (« Escouade à distance › Le mode serveur », « L'API distante »). Ce ticket sert la page et tient sa surface ; la page qui se connecte (la marque lue, l'appairage, l'identité de l'appareil) est BC-2.

- **La build web** (`vite.web.config.ts`, `npm run build:web`) : la configuration du bureau, chaque module `@tauri-apps/*` remplacé par un bouchon (`src/web/tauri-refused.ts`, `STUBS`) dont chaque export refuse d'une `TauriUnavailableError` (le module, le nom) : une promesse refusée pour `invoke`, `open`, `listen`, une exception pour `getCurrentWindow()`, une classe qu'on ne construit pas pour `Channel`. Jamais un `null`. Un module ou un nom sans bouchon fait échouer la build. `import.meta.env.ESCOUADE_WEB` vaut `true` : les tests de `'__TAURI_INTERNALS__' in window` (`App.svelte`, `transport.ts`, `main.ts` : What's up ? attend `app.ready` comme dans la fenêtre) tombent à la minification. Le plugin `escouade-no-tauri-in-bundle` refuse un paquet qui garde `__TAURI_INTERNALS__` ou `ipc.localhost`. `public/` est celui de la fenêtre, copié tel quel : What's up ? (`/whats-up/whats-up.js`, que charge `index.html`, et ses notes), les images de la visite des fonctionnalités, le logo. Le paquet (2026-11-28, après What's up ?) : 289 fichiers, 33 Mo.
- **La page dans le binaire** (`crates/escouade-web`) : son `build.rs` lit le dossier que nomme `ESCOUADE_WEB_DIST` (`dist-web`, relatif au dépôt), tout son arbre, `index.html` en tête (un nom qu'il ne servirait pas tel quel, un lien, une marque de Tauri : la build s'arrête), chacun compressé par gzip (niveau 9, sans date), et une marque `escouade-web-page:<fichiers>:<octets>:<compressés>`. Sans la variable, aucune page : un build de développement ou des tests ne compresse rien et ne recompile rien quand `dist-web/` change. Seul `bin/escouade-server.rs` nomme ce crate (`server_main_with`) : l'app de bureau ne l'emporte pas. La release construit la page avant le binaire (`npm ci`, `npm run build:web`, puis `ESCOUADE_WEB_DIST=dist-web`) ; `scripts/server-package.sh` refuse un `escouade-server` sans la marque (`ESCOUADE_NO_WEB_PAGE=1` pour les archives de debug de la CI et de `server-install-test.sh`). Le poids ajouté au binaire : 12,7 Mo (12 653 696 octets, mesuré le 2026-11-28 sur un build de debug x64 sous Linux, `strip`, après What's up ? ; la page fait 33,9 Mo, 12,6 Mo compressée : les images de `public/` se compressent mal ; sans `public/`, elle ajoutait 7,5 Mo). Changer la page ne recompile que ce petit crate et relie le programme (15 s), jamais le cœur.
- **Servie sur demande** : `--browser` ou `ESCOUADE_SERVER_BROWSER=1` (`1`, `true`, `on`, `yes`, comme `--gate`), dans l'aide en français et en anglais. Sans la page dans le binaire, `--browser` refuse de démarrer et dit pourquoi. Éteint (le défaut), rien ne change : aucune requête n'est lue avant tungstenite, aucune page, aucune `Origin` web acceptée. Allumé, sur la socket du serveur seulement (jamais par le tunnel du téléphone ni Tailscale) : la tête de chaque requête est lue d'abord (16 Kio au plus, dans le délai de la poignée de main et ses bornes) ; une requête avec `Upgrade` repart vers tungstenite telle quelle (`Prefixed`), une autre est celle de la page (`RemoteApi::page_request`) : `GET` ou `HEAD`, `/` (`index.html`, sa requête ignorée ; `/index.html` n'est pas une autre adresse) et `/<chemin>` de chaque autre fichier de la page (`assets/…`, `whats-up/…`, `features/…`, `logo.svg`), le chemin cherché tel quel dans la table (ni décodage, ni `..`, ni segment caché, la casse comptée) ; le reste 404, une autre méthode 405. La connexion se ferme après la réponse. `gzip` quand le client le prend (`Accept-Encoding`, `Vary`), décompressé sinon.
- **Les en-têtes de chaque réponse** (`remoteapi::page`) : la CSP de la fenêtre lue dans `tauri.conf.json` (`include_str!`), sans les schémas de Tauri (`ipc:`, `asset:`, leurs `*.localhost`, `ws://127.0.0.1:*`) : `style-src 'self' 'nonce-<16 octets aléatoires>'` tiré à chaque réponse et posé sur chaque `<style>` hors des scripts (`<style id="escouade-style-nonce">` compris, que `lib/style-nonce.ts` lit), `style-src-attr 'unsafe-inline'`, `script-src 'self' 'wasm-unsafe-eval'` (plus l'empreinte SHA-256 des scripts en ligne d'un HTML de `assets/` : les trois de la vue VS Code, comme Tauri le fait), `connect-src 'self' blob: data:` et `ws://<Host>` (boucle locale) ou `wss://<Host>` (nom déclaré), `object-src`, `base-uri`, `form-action`, `frame-ancestors 'none'` ; `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Cross-Origin-Opener-Policy` et `Cross-Origin-Resource-Policy: same-origin`, `Permissions-Policy: microphone=(), camera=(), geolocation=()` ; `assets/` en `public, max-age=31536000, immutable` (leurs noms sont tirés de leur contenu) ; le reste en `no-cache`, avec un `ETag` (l'empreinte du fichier) et `304` sans corps quand `If-None-Match` le nomme, sauf `index.html` et un HTML, dont le nonce change à chaque réponse ; un refus en `no-store`. Le nonce n'est posé sur un `<style>` ni dans un script ni dans un commentaire. Aucun `Access-Control-Allow-Origin`, aucun cookie. **Sous un nom déclaré** (la page en `wss://<Host>`, derrière un proxy https ou par le certificat propre du serveur), chaque réponse, un refus compris, porte `Strict-Transport-Security: max-age=31536000` (ESC-951) : le navigateur qui a vu la page une fois y revient en https, même tapée sans `https://` ; sans `includeSubDomains`, qui toucherait les autres noms du domaine. Sur la boucle locale, en http, jamais. Un `Host` d'une autre forme qu'un nom et un port est refusé (400) avant d'entrer dans la CSP.
- **La marque** : `<meta name="escouade-served" content="escouade-server" />`, posée dans `index.html` avant la balise du nonce (`page::SERVED_MARK`). BC-2 en déduit que la page est servie ; jamais de l'absence de Tauri.
- **Les origines** (`guard`, `names`, `page_origin` dans `remoteapi/server.rs`) : allumé, sur la boucle locale, `Origin: http://<Host>` quand le `Host` est de la boucle (le port du tunnel, celui que l'utilisateur a choisi), et `https://<nom>[:port]` pour un nom de `--allow-host`. Refusés : l'`Origin` d'un autre port de la boucle (le serveur de dev d'un agent), un `Host` rebondi (DNS rebinding), `http://` d'un nom déclaré (un proxy sans TLS ferait passer l'interface et la preuve de l'appareil en clair), un autre nom en https, un `X-Forwarded-Proto` (jamais lu). Toujours, allumé ou non : un `Host` ou une `Origin` donnés deux fois, une URI absolue d'une autre autorité que le `Host` (ESC-688). Les requêtes de la page passent les mêmes contrôles que la WebSocket ; un refus est dit dans le journal et **ne compte pas** comme une poignée de main ratée de sa source : il ne devine aucun secret (BC9-04, ESC-74, ci-dessous).
- **L'image et les exemples** : l'image prend `ESCOUADE_SERVER_BROWSER` comme les autres variables ; le `Dockerfile`, `docker-compose.yml` et l'exemple de Coolify le laissent éteint et le disent en commentaire.
- **Les essais** : Rust (`remoteapi::page::tests` : la CSP de la fenêtre adaptée, gzip, les empreintes, le nonce jamais dans un script ; `remoteapi_tests` : éteint, `/` en 404 et aucune `Origin` web ; allumé, la page, ses en-têtes et un nonce par réponse, gzip, `HEAD`, 405 ; les origines acceptées et refusées (autre port, rebinding, `http://` d'un nom, `X-Forwarded-Proto`, en double, autorité, `Host` d'une autre forme, le tunnel) ; les chemins refusés (`..`, encodés, sous-dossier, casse, `/index.html`, `/whats-up/../`, `/whats-up/./`) ; les fichiers de `public/` à leur chemin, `no-cache`, leur `ETag` et le `304` ; `server_tests` : `--browser` et sa variable, l'aide, le refus sans page, la page servie par `serve` sur le port de l'API) ; Vitest (`src/web/web-build.test.ts` : les bouchons refusent, chaque import de `@tauri-apps/*` de l'interface a le sien, un module sans bouchon échoue, une vraie build sans `__TAURI_INTERNALS__` ni `ipc.localhost`, une build qui garde `ipc.localhost` échoue, les adresses d'`index.html` hors de `src/` sont des fichiers de `public/` et une page qui charge un script de son `public/` se construit (le cas de What's up ?) ; `scripts/server-deploy.test.ts` : la release construit la page avant le binaire, les exemples la laissent éteinte) ; `scripts/server-trial.sh` (éteint : pas de page, l'`Origin` de la page refusée ; allumé avec un binaire qui porte la page : la page et ses en-têtes, son `Origin` acceptée, celle d'un autre port refusée ; sans la page : `--browser` refusé) ; l'essai dans l'Ubuntu de WSL (ci-dessous).
- **L'essai** (2026-11-28, Ubuntu de WSL, build de debug) : `server-trial.sh` passe avec le programme qui porte la page (éteint : pas de page, l'`Origin` de la page refusée ; `ESCOUADE_SERVER_BROWSER=1` : la page, ses en-têtes, son `Origin` acceptée, celle de `:5173` refusée) et avec celui qui n'en a pas (`--browser` refusé, la raison dite). `curl -D -` sur `escouade-server --browser --allow-host escouade.example.org` : `index.html` en 200 avec la CSP (`'nonce-…'` différent à chaque réponse, `ws://127.0.0.1:<port>`), `nosniff`, `no-referrer`, COOP, CORP, `Permissions-Policy`, `no-cache`, la marque et le nonce dans la page ; `/assets/index-….js` en gzip (720 Ko pour 2,65 Mo), `immutable` ; `/assets/../index.html`, `/assets/%2e%2e/index.html`, `/favicon.ico`, `/logo.svg` en 404 ; un `Host` d'ailleurs en 403, deux `Host` en 400 ; la WebSocket : `Origin: http://127.0.0.1:<port>` en 101, `http://127.0.0.1:5173` en 403, `https://escouade.example.org` en 101, `http://escouade.example.org` en 403. Construits avec `ESCOUADE_WEB_DIST`, `escouade-hook` et `escouade-plugin` n'ont pas la marque : seul `escouade-server` emporte la page. Rejoué après What's up ? (même jour, page de 289 fichiers) : `server-trial.sh` passe avec et sans la page, `/logo.svg` en 200, `/whats-up/whats-up.js` en 200 `no-cache` avec son `ETag` (les octets de `public/whats-up/whats-up.js`), en 304 quand `If-None-Match` le redonne, `/whats-up/index.json` et `/whats-up/en/index.json` en 200, `/whats-up/../index.html` en 404.
- **La suite** : la page qui se connecte (BC-2), ce qui change de machine dans le navigateur (BC-3), les plugins (BC-4), la socket Unix (BC-5), `install.sh --browser` (BC-6), l'e2e (BC-7) et le site (BC-8) sont faits, ci-dessous et plus haut ; reste la revue de sécurité (BC-9).

### Le service systemd, BC-6 (ESC-707, 2026-11-28) : ce qui n'est pas relancé, `--browser`, `--archive`

- **Les codes de sortie** (`server::EXIT_FAILED`, `EXIT_INVALID`, `EXIT_HELD`, `server::exit_code`) : 1 une panne, 2 les arguments ou la configuration refusés (`parse` ; `server::Invalid`, que `browser_page` rend sans la page), 3 le dossier tenu (`headless::FolderHeld`, l'erreur typée d'`InstanceLock::acquire`, que `serve` laisse passer telle quelle) ou la socket tenue (`server::Held`, le `taken` de `server::socket`). Les refus de la socket par son chemin ou ses dossiers (`refuse!` de `server::socket`) sont des `Invalid` : 2. Avant, ils sortaient en 1, relancés en boucle. Le code se lit de la chaîne des erreurs (`anyhow::Error::chain`), jamais du texte. `--help` les dit en fr et en en.
- **`install.sh`** : les deux unités ont `RestartPreventExitStatus=2 3` à côté de `Restart=always` ; l'attente de `health` s'arrête dès que le service est `failed` et dit son `ExecMainStatus` (2, 3, ou un autre). `--browser` ajoute `Environment=ESCOUADE_SERVER_BROWSER=1` après `ExecStart` (par `sed`, pour ne laisser aucune ligne vide quand il est éteint), `--no-browser` le retire, rien des deux garde ce que l'unité posée avait et le dit. `--archive <fichier>` lit `<fichier>.sha256` et `<fichier>.sig` à côté, les vérifie par les mêmes fonctions qu'un téléchargement (`check_sha256`, `verify`), puis prend la version du programme de l'archive ; « déjà installé » demande la même version et le même programme (`cmp`). `--insecure-unsigned` (avec `--archive` seul) passe `verify` et l'écrit en grand sur les deux sorties.
- **Les essais** : Rust (`server_tests` : les trois codes, `main` sur des arguments faux et sur `--browser` sans page, le verrou pris deux fois, une erreur enveloppée, l'aide) ; Vitest (`scripts/server-deploy.test.ts` : les deux unités, leurs codes égaux aux constantes de `server/mod.rs`, ni 0 ni 1, `--browser` et `--archive`) ; `scripts/server-install-test.sh` (une copie de l'unité sur le même dossier : `failed`, `ExecMainStatus=3`, `NRestarts=0` après 10 s ; la même avec `--no-such-option` : 2 ; un `SIGKILL` relancé ; `--browser` puis une relance sans lui puis `--no-browser`, la page servie ou, sans elle, refusée en 2 et dite ; `--archive` non signée, signée d'une autre clé, à la SHA-256 fausse, signée et rejouée, `--insecure-unsigned`). Passé le 2026-11-28 dans l'Ubuntu de WSL, en entier, avec les deux programmes de la 2.3.0-beta.2 (avec et sans la page), puis rejoué après la fusion de la socket d'ESC-706 sur la 2.3.0-beta.3 : le service sur sa socket par défaut, le jumeau sans `RuntimeDirectory` (systemd retirerait sinon `/run/escouade-server`, et la socket du vrai serveur avec, à l'arrêt du jumeau), un jumeau sur la même socket et un autre dossier (3), une socket dans un dossier ouvert aux autres (2), la page lue par la socket (`curl --unix-socket`) ; `server_socket_tests` (les codes de la socket) et `server_tests` passent sous Linux. Le service d'un utilisateur retire d'abord un `esc-user` laissé par un essai arrêté en route (`loginctl terminate-user`, puis `userdel`). Le test attend maintenant le canal de la version installée (une bêta met le canal bêta : la 2.3.0-beta.1 le faisait échouer).

### Le client navigateur, BC-2 (ESC-711, 2026-11-28) : le navigateur comme client, une clé WebCrypto et un défi signé

L'étude est [`BROWSER-CLIENT-STUDY.md`](BROWSER-CLIENT-STUDY.md), §§ 1, 2 et 10 (B2 : la clé WebCrypto) ; la spec le décrit (« L'API distante › La poignée de main d'un navigateur », « Le mode serveur › Le client navigateur »). Rien du fork d'OshOEz n'est repris : il garde un jeton dans le `localStorage`, la page servie ici n'en voit jamais.

- **L'appareil d'un navigateur** (`src/lib/poste/identity.ts`) : une clé ECDSA P-256 faite par `crypto.subtle.generateKey(…, false, ['sign', 'verify'])`, gardée dans IndexedDB (`escouade-browser-client`, magasin `device`, clé `this`) comme l'objet `CryptoKey` lui-même (clone structuré), jamais ses octets ; avec l'id de l'appareil (pas un secret), son nom et l'origine de la page. Aucun jeton : rien dans `localStorage`, `sessionStorage`, un cookie, un en-tête ou l'adresse. La seule chose gardée dans `sessionStorage` est la version du serveur pour laquelle la page s'est rechargée (ci-dessous).
- **L'appairage** (`{"t":"pair","code","name","publicKey","browser"}`, dans la WebSocket, pas de route HTTP) : la clé publique en SPKI (base64), le nom du navigateur tiré de l'agent utilisateur (un nom montré, jamais cru). Le cœur ne prend une clé de navigateur que **de la page servie** (l'`Origin` de la page, `--browser` allumé, sur la boucle locale : `the_page_s`), d'une forme de P-256 (`proof::valid_key` : l'en-tête SPKI de la courbe et un point non compressé), jamais avec la clé d'un téléphone ; sinon `pairing`, raison `key`, **le code attend encore** (lu avant lui). Il garde l'appareil dans `remote-devices.json` avec `browser: { publicKey, name, origin }` et la portée d'un poste ; il ne fait ni ne rend aucun jeton (`Paired.token` vide), n'écrit rien au trousseau. Un code d'un QR de téléphone n'appaire pas de navigateur.
- **La connexion** (`remoteapi::proof`, `RemoteApi::prove`) : `{"t":"prove","version","device","session"}` à la place du `hello` ; le serveur répond `{"t":"challenge","challenge"}` (32 octets de `getrandom`, base64url) fait pour **cette connexion seule**, qui vit **10 s** (`Limits::challenge`) et sert **une fois** ; la page signe `escouade-browser-proof/v1\n<purpose>\n<défi>\n<origine>\n<appareil>\n<version>` (`connect`, ou `forget`) et répond `{"t":"proof","challenge","signature"}` (`r || s`, base64) ; le serveur compare le défi rendu à celui qu'il a envoyé en temps constant, refait le message avec l'`Origin` qu'il a lue lui-même et vérifie la signature par `ring` (ECDSA P-256 SHA-256, forme fixe). Puis la suite de la poignée de main (la stratégie, la version, les places, la session) comme pour un jeton.
- **Les refus** (`token`, avec la version du serveur) : pas de la page, une clé d'appareil présentée avec un jeton (l'en-tête du téléphone compris), un appareil à jeton présenté comme un navigateur, un appareil inconnu ou révoqué (avec la trace de sa révocation, gardée par son id : il n'a pas de jeton), aucune réponse dans les 10 s, une réponse d'une autre forme, le défi d'une autre connexion (un défi rejoué), une signature d'une autre clé, d'une autre origine, d'un autre appareil, d'un autre but ou d'une autre version. **Chacun compte comme une poignée de main ratée de sa source**, comme un jeton faux (une preuve fausse devine un secret ; un refus d'`Origin` ou de `Host` avant la WebSocket ne compte pas, BC9-04). Le journal dit la raison, jamais le défi, la signature ni la clé.
- **Les appareils à jeton ne changent pas** : bureau et téléphone gardent leur jeton et le `hello` ; la variante s'ajoute. Un appareil à clé n'est jamais trouvé par un jeton (`Devices::find` l'écarte : il n'en a pas), ni par l'id de l'appareil ni par sa clé publique donnés comme jeton.
- **La révocation** ferme ses connexions comme pour les autres (`cut`, `sync_devices`) ; sa trace (`remote-revoked.json`) prend l'empreinte de son id. **« Oublier ce serveur »** : `prove` avec `forget: true`, le défi signé pour `forget` (une preuve faite pour se connecter ne vaut pas), puis l'appareil révoqué par lui-même (`unpaired`), comme `unpair` (S15) ; la page efface ensuite sa clé, même si le serveur n'a pas répondu (elle dit alors de le révoquer avec `escouade-server devices revoke`).
- **`escouade-server devices`** : « Tablette  (Navigateur · Chromium · 127.0.0.1:8765) » (`Device::kind`).
- **La page** (`src/lib/browser-client.svelte.ts`, `src/components/browser/`) : la marque de BC-1 (`<meta name="escouade-served">`, `poste::servedPage`) la met sur `RemoteTransport` à `ws(s)://<location.host>/remote` (`pageSocketUrl`) ; sans elle, rien ne change (l'IPC, ou le lien `__ESCOUADE_REMOTE__`). Les appels attendent l'appairage (`attachRemote`). Sans appareil, l'écran d'appairage (`BrowserPairing.svelte`, sur toute la page : le code, le nom, les refus `none`, `expired`, `wrong`, `wait`, `key` dits) ; la clé n'est gardée qu'une fois appairée. Puis l'interface, la reprise de la fondation 2b telle quelle, la bande de reconnexion de la fenêtre. Le refus `token` efface la clé et ramène l'appairage avec la trace (`revoked`) ; un nouvel appairage relit la page du serveur. Le refus `version` recharge la page **une fois par version du serveur** (`sessionStorage` : `escouade-reloaded-for-server`), puis le dit au lieu de recharger encore. « Oublier ce serveur » est dans Réglages › Serveurs de la page (`BrowserForget.svelte`), à la place des serveurs du poste. `import.meta.env.ESCOUADE_VERSION` donne la version de la page (`package.json`, celle du serveur).
- **La façade `poste`** (`src/lib/poste/`) : ce que l'interface demande à la machine où elle s'affiche, hors du cœur (`transport.ts` reste le seul accès au cœur) : choisir un fichier ou un dossier (`pick`), ouvrir un lien dehors (`openUrl`), la fenêtre (`window()` : la barre de titre, le thème, la taille, le zoom de la webview ; `hasWindow`), les événements entre fenêtres (`listen`). Trois réalisations : la fenêtre (`window.ts`, par Tauri, ce qui existait), le navigateur (`browser.ts`), les tests (`testing.ts`). Dans le navigateur, ce que BC-3 et BC-4 ne font pas encore **est refusé et dit** (`PosteRefusal`, nommée : `dialog`, `opener`, `window`, `events`, `desk`), jamais un `null` ; un geste qui le demande le dit en toast (`poste/say.ts` : `pickHere`, `openOutside`) ; la barre de titre n'offre pas les boutons d'une fenêtre qui n'existe pas, le thème et le zoom restent ceux de la page ; les commandes du poste (`local`, `desk`) sont refusées (`refuseDesk`). Les quatorze modules qui importaient `@tauri-apps/*` passent par elle ; `transport-only.test.ts` vérifie qu'**aucun module hors de `transport.ts` et de `poste/window.ts` n'importe `@tauri-apps/*`**, imports dynamiques compris.
- **Les essais** : Rust (`remoteapi::proof::tests` : le message signé, chaque champ qui change, une autre clé ; `remoteapi_tests` : l'appairage par clé publique sans jeton, le défi signé accepté et servi ; rejoué sur une autre connexion, signé pour une autre origine, par une autre clé, pour un autre but, venu d'une autre `Origin`, en retard ; trois signatures fausses qui font refuser les codes de la source (`wait`) ; un jeton vide, l'id ou la clé publique comme jeton, l'en-tête du téléphone, un appareil à jeton présenté comme un navigateur, une clé sans la page, avec celle d'un téléphone, illisible, la page éteinte ; la révocation qui ferme la connexion et dit la trace, « Oublier » qui révoque ; `server_tests` : un vrai `escouade-server` avec la page, l'appairage, la preuve, un appel, la liste, la révocation par un autre process, le journal sans défi, signature, clé ni code) ; Vitest (`poste/poste.test.ts`, `poste/identity.test.ts` : la clé non extractible, `exportKey` refusé, le message, la signature vérifiée par la clé publique ; `browser-client.test.ts` : la marque, l'appairage, aucun jeton dans le stockage, les cookies ni les messages, la preuve vérifiée, les refus du code, la révocation, le rechargement une fois par version, « Oublier » ; `components/browser/browser.test.ts` ; `transport-only.test.ts`) ; l'essai ci-dessous.
- **L'essai** (2026-11-28, Ubuntu de WSL, build de debug avec la page) : `escouade-server --browser` sur un dossier neuf, une redirection locale en Node à la place de `ssh -L`, la page ouverte dans Chromium (Playwright, 1280 × 800). La page servie montre l'appairage ; un code sans `pair` est refusé et dit (« Aucun code n'attend… ») ; le code d'`escouade-server pair` appaire, l'interface du serveur vient ; dans IndexedDB, un `CryptoKey` ECDSA P-256 `extractable: false`, `exportKey('pkcs8')` refusé (`InvalidAccessError`) ; ni cookie, ni rien dans l'adresse, `localStorage` (le thème et What's up ?) et `sessionStorage` sans jeton ; `escouade-server devices` dit « (Browser · Chrome · 127.0.0.1:<port>) » (la langue du système de WSL) ; la redirection coupée, la bande « Connection to the core lost · retrying… », puis la reprise par un nouveau défi ; la page rechargée se reconnecte par sa clé sans appairage ; `devices revoke` la ramène à l'appairage avec la trace (« … was revoked on November 28, 2026 ») ; appairée de nouveau (la page relue), Réglages › Serveurs montre « This browser » et « Forget this server », qui révoque l'appareil sur le serveur (« No paired device ») et efface la clé d'IndexedDB ; aucune erreur dans la console de la page. L'essai a trouvé un défaut, corrigé : « Oublier » révoquait l'appareil pendant que la connexion de la page était encore ouverte, qui repartait en reprise ; la page ferme maintenant sa connexion d'abord.
- **La revue de sécurité de BC-2** (2026-11-28, rien de bloquant ; défi, signature, appairage, `Host`/`Origin`, CSP et stockage jugés solides), quatre points traités :
  - **La preuve liée à l'origine de l'appairage** : `prove()` compare l'`Origin` de la connexion à `browser.origin` de l'appareil avant tout défi. Sans cela, un appareil appairé sur `http://localhost:<port>` se prouvait sur `wss://<nom>` (`--allow-host`) : une page servie plus tard sur `localhost:<port>` faisait signer pour `https://<nom>`, et un client hors navigateur y ouvrait une session de poste. Essai : `remoteapi_tests::a_browser_s_proof_is_bound_to_the_origin_it_was_paired_from`.
  - **Aucun Service Worker** : `http://localhost:<port>` est un contexte sûr, et une page servie une fois sur cette origine pouvait y laisser un Service Worker qui sert sa page et signe à chaque ouverture. Le serveur répond à toute requête `Service-Worker: script` (tout chemin, après le contrôle des noms) par `page::SERVICE_WORKER_GONE`, un script qui se met à la place, se désinscrit et recharge ses fenêtres, en `no-store` ; la page désinscrit au démarrage tout Service Worker de son origine (`dropServiceWorkers`, avant de lire sa clé) ; aucune source n'en inscrit (`transport-only.test.ts`) ; l'écran d'appairage, la spec et ce document disent de garder ce port à Escouade seul. Essais : `remoteapi_tests::a_service_worker_s_script_is_always_the_one_that_unregisters`, `browser-client.test.ts`.
  - **Ce que cette défense couvre, et ce qu'elle ne couvre pas** (BC9-03, ESC-75, 2026-12-05) : elle retire un Service Worker étranger **après une ouverture** de la page d'Escouade (`SERVICE_WORKER_GONE` à la revérification, `dropServiceWorkers`/`dropForeignWorkers` au démarrage) ; avant, il a pu servir sa page et faire signer la clé. Trois autres voies d'un programme servi sur ce port local, **avant ou après** la redirection, restent ouvertes et aucun code du serveur ne les ferme, puisqu'il n'est pas contacté : un fichier `assets/` empoisonné dans le cache HTTP (`immutable`), qui s'exécute dans la vraie page ; la page `/` gardée en cache ; un onglet resté ouvert, qui attend le retour du serveur. Le risque est inhérent à l'origine `http://127.0.0.1:<port>` (l'étude l'écrit : « toute page servie plus tard sur la même origine »). Pas de nouvelle défense, des textes justes : l'écran d'appairage (`browser.pair.portNote`), la sortie d'`install.sh` (étape 4) et la doc du serveur disent qu'un autre programme servi sur ce port, avant ou après, agit comme ce navigateur tant qu'une de ses pages reste ouverte ou en cache ; qu'on garde à Escouade seul un port local **peu commun** (`install.sh` propose `47823`, `PAGE_PORT`, avec sa propre ligne `ssh -N -L 47823:…`, plutôt que `46480` ou `8765`) ; qu'après l'avoir prêté, on fait « Oublier ce serveur » puis on appaire de nouveau. Essais : `browser.test.ts` (fr, en), `server-deploy.test.ts`, `tests/browser/pairing.spec.ts`, `scripts/server-install-test.sh`.
  - **La trace d'un navigateur révoqué** se hache dans son domaine (`escouade-browser-device:`), qu'aucun jeton n'atteint (`escouade-device:` + jeton) : `hello{token:"browser-device:<id>"}` lisait la trace. Essai : `remoteapi_tests::no_token_reads_the_trace_of_a_revoked_browser`.
  - **Un défi en retard** est refusé à part (`codes::CHALLENGE`, « challenge »), plus en `token` : la page gardait de quoi effacer sa clé d'un appareil valide. Il n'arrête pas les essais (`FINAL` de `transport.ts`) et la clé reste. Essais : `a_challenge_replayed_late_…`, `browser-client.test.ts`.
- **Pas encore** : « Mettre à jour le serveur » depuis la page (son `updateServer` demande un jeton) ; la revue de sécurité (BC-9). Ce qui change de machine (BC-3), les plugins (BC-4), l'e2e (BC-7) et le site (BC-8) sont faits, ci-dessous.

### Le client navigateur, BC-3 (ESC-714, 2026-12-03) : ce qui change de machine dans le navigateur

L'étude est [`BROWSER-CLIENT-STUDY.md`](BROWSER-CLIENT-STUDY.md), §§ 6 et 8 ; la spec le décrit (« Ce qui change de machine », « Le poste et le navigateur, ligne par ligne ») ; la décision proposée est `dans-le-navigateur-un-fichier-d-un-agent`. Rien du fork d'OshOEz n'est repris. La règle : rien de ce que le serveur envoie ne s'ouvre ni ne s'exécute dans la page sans un geste, et un geste sur un fichier d'un agent est un téléchargement.

- **Où le code le sait** : `connection.svelte.ts` gagne `inBrowserPage()` (la marque de la page, lue une fois ; `setInBrowserPage` pour les tests), `coreElsewhere()` (un serveur, ou la page) et `coreMachine()` (le nom et `compte@machine` du `welcome` dans la page, l'espace sur un serveur) ; ce qui change de machine passe par eux plutôt que par `onServer()` (le panneau Fichiers pour « Ouvrir le dossier », aucune origine de fichier, `ServerFolders` et `CloneRepo` dans « Nouveau projet », l'onboarding sans « Parcourir… »).
- **Les fichiers joints** : le `<input type=file>`, le glisser-déposer et le collage du navigateur donnent des `File`, copiés par `copyToDisk` (`attach_open`, `attach_chunk` en trames binaires, `attach_finish`) dans la WebSocket de la page ; `fileOrigins` n'en donne aucune origine (`coreElsewhere`). Les bornes de la copie sont celles d'avant.
- **Le presse-papiers** (`poste/browser.ts`, `clipboardImage`) : les fichiers de l'évènement `paste` d'abord, sinon `navigator.clipboard.read()` au geste (une image PNG, JPEG, GIF ou WebP) ; un refus du navigateur donne `null`, jamais une lecture par le cœur du serveur (`clipboard_image` n'a pas de presse-papiers).
- **Les fichiers reçus** (`poste/received.ts`) : `receive()` de `server-moves` fait, dans la page, `downloadReceived(nom, octets)` : un `Blob` `application/octet-stream`, un `<a download>` créé hors du document (la garde des liens ne le voit pas, aucun script de la page non plus), au nom assaini (`safeName`, comme `attachfiles::safe_name`), cliqué, `URL.revokeObjectURL` aussitôt. Le type lu dans les octets (`kindOfBytes` : PE, ELF, Mach-O, `#!`, PDF, PNG/JPEG/GIF/WebP, et une page HTML ou SVG) ou le nom (`runnable.ts`) : un programme, un script ou une page est `runnable`. `SentFiles` : « Voir » (la visionneuse, `<img>` de la copie du cœur) pour une image, « Ouvrir dans l'éditeur » pour un PDF ou un texte, « Télécharger » pour tout ; un programme, un script ou une page n'a que « Télécharger », avec la mise en garde dans la ligne et dans le message qui suit. La visionneuse enregistre par le même téléchargement et n'a ni « Ouvrir » ni « Afficher dans le dossier » pour un fichier du serveur ; une demande de la boîte « À toi » a « Télécharger » à la place d'« Ouvrir » et d'« Enregistrer sous… ».
- **Les notifications** (`poste/alerts.ts`, `BrowserAlerts`, monté par `App.svelte` dans la page à la place de `showHostEvent`) : `arm()` écoute `pointerdown` et `keydown` ; au premier geste, `Notification.requestPermission()` une fois si `osNotifications` est allumé et que rien n'a été répondu, et l'`<audio>` du carillon (`chimeWav()`, le WAV de `notify::chime_wav` refait ici, en `blob:` de la page) ; `notify` : rien si l'onglet est regardé (`visibilityState` et `hasFocus`), si elles sont éteintes ou non permises, sinon `new Notification(titre, { body, tag: 'escouade-alert-<id>' })`, dont le clic fait `window.focus()`, la ferme et appelle `host_notification_click` ; `waiting` met « (3) » devant le titre de l'onglet ; `chime` joue après un geste ; `flash` et `open` ne font rien. Réglages › Notifications dit ce que le navigateur a répondu.
- **Les liens** (`poste/browser.ts`, `openInTab`) : `http`, `https`, `mailto`, `tel` seuls, `window.open(url, '_blank', 'noopener,noreferrer')`, tout autre refusé (`PosteRefusal` `opener`) ; `opener.openUrl` et `links.openOutside` y passent dans la page (`open_url` est du bureau). Une adresse de bouclage du serveur (`loopbackPortOf`) n'est pas réécrite ni ouverte d'elle-même : `sayTunnel` (`poste/tunnel.svelte.ts`) montre `BrowserTunnel.svelte` : « Ouvre un tunnel vers le port 5173 du serveur », la ligne `ssh -N -L 5173:127.0.0.1:5173 <compte>@<machine>` (`tunnelLine`) à copier, « Ouvrir localhost:5173 » au geste. Les pages de lancement et « Navigateurs » (`devpage_open`, du bureau) prennent ce chemin dans la page.
- **La connexion d'un compte** (`ServerSignIn`) : la page de connexion dans un onglet au clic ; un retour par `localhost` donne la ligne `ssh -L` de son port à copier (`signin-tunnel`), rien n'est relayé ; un code à coller ou d'appareil, comme sur le poste.
- **Le logo** (`project-logo.svelte.ts`) : `chooseFiles` (un `<input type=file>` de la page, `accept` des extensions d'un logo), 1 Mo au plus dit avant l'envoi, lu en `data:` pour l'aperçu, ses octets par `set_project_logo_bytes`.
- **Ce qui manque, dit** : `BrowserMissing.svelte` dans Réglages › Serveurs de la page (sous « Oublier ce serveur ») : la voix, les ports relayés (avec la ligne `ssh -L` à copier), le retour par `localhost` d'un compte, la mise à jour, « Afficher dans l'Explorateur » ; Réglages › Voix ne montre que la voix absente ; le micro est grisé et le dit (`mic-browser`) ; Réglages › Général dit que la page se met à jour avec le serveur, et `watchForUpdates` ne tourne pas dans la page ; « Choisir un fichier ou un dossier » de la machine du navigateur est refusé en disant pourquoi.
- **`fs_browse` n'est pas borné au dossier personnel** du compte du service, examiné ici : il ne liste que des noms de dossiers, sans les cachés (aucun fichier, donc aucun fichier privé de `fence`), et un appareil appairé a déjà le shell du compte par ses terminaux : une borne ne protégerait rien et empêcherait `/srv`, `/opt` ou un volume monté.
- **Les essais** : Vitest (`poste/browser-moves.test.ts` : le type lu dans les octets, le nom assaini, le `Blob` `octet-stream` révoqué aussitôt et hors du document, un HTML, un SVG et un HTML nommé `.png` jamais navigués, un script et un programme `runnable` ; la permission au premier geste seulement et seulement allumées, une par alerte, rien si l'onglet est regardé, le clic rendu au serveur, le titre, le carillon après un geste, `open` ignoré ; `noopener,noreferrer` et les adresses refusées ; le presse-papiers ; `poste/attach-served.test.ts` : un fichier joint par les corps bruts de la WebSocket de la page servie, sans origine, le presse-papiers lu par le navigateur ; `components/browser/moves.test.ts` : `SentFiles` (« Télécharger » seul et la mise en garde pour un script, une page HTML et un SVG, cinq téléchargements `octet-stream` sans `received_save` ni `open_url`), une demande de la boîte, `ServerSignIn` et sa ligne `ssh -L`, `BrowserMissing`, le micro grisé, les liens, le tunnel, « Nouveau projet » et le logo par ses octets ; `poste.test.ts` mis à jour) ; l'essai ci-dessous.
- **L'essai** (2026-12-03, Ubuntu de WSL, build de debug avec la page, un faux Claude Code) : `escouade-server --browser` sur un dossier neuf, la page dans Chromium (Playwright, 1280 × 800, depuis Windows), `Notification` remplacé par un enregistreur et `hasFocus` piloté par un script d'initialisation, les envois de la WebSocket lus. Appairée, la page demande la permission des notifications au premier geste, une fois en tout ; « Nouveau projet » dit « Les dossiers sont ceux de `<machine>` (`<compte>@<machine>`), pas de ce poste » et prend `demo-api` dans les dossiers du serveur. Un `.zip` joint part par `attach_open`, une trame binaire de 31 octets, `attach_chunk` et `attach_finish`, et l'agent du serveur lit sa copie (« Lu : export-du-poste.zip=22 »). L'onglet non regardé, la fin d'un tour donne une notification (`demo-api · agent-1`, `tag` `escouade-alert-2`), dont le clic envoie `host_notification_click` ; l'onglet regardé, aucune. Les fichiers d'un agent (deux images, un PDF, `rejouer.sh`, un `.docx`) : le PDF a « Ouvrir dans l'éditeur » et « Télécharger », le script « Télécharger » seul avec la mise en garde ; téléchargé depuis un `blob:`, son contenu intact, la page à la même adresse, aucun onglet ouvert, la mise en garde redite ; aucune erreur dans la page. Trois passages de suite sur un dossier neuf, tous verts. Ce que l'essai a appris : Entrée pendant la copie d'un fichier joint ne fait rien (« Envoyer » est grisé jusqu'à la fin de la copie, comme sur le poste), et la copie de la page prend un aller-retour de plus.
- **Pas encore** : un relais des ports dans l'API (pour le navigateur et le téléphone), la voix dans le navigateur, la revue de sécurité du client navigateur (BC-9). Les plugins (BC-4) et l'e2e (BC-7) sont faits, ci-dessous.

### Le client navigateur, BC-4 (ESC-715, 2026-12-03) : la vue Plugins et le store dans le navigateur

L'étude est [`BROWSER-CLIENT-STUDY.md`](BROWSER-CLIENT-STUDY.md), § 7 ; la spec le décrit (« Le store dans l'app › Dans le navigateur ») ; la décision proposée est `vue-plugins-dans-le-navigateur-dossier-d`. Rien du fork d'OshOEz n'est repris.

- **La vue Plugins** est sur le rail de la page comme dans la fenêtre : toutes ses commandes sont servies à un poste (`served(computer)` ou `moves_served(computer)`), sauf `deep_links_take` (du bureau). Le store, les dépôts git, les mises à jour, les réglages et les pages d'un plugin marchent tels quels ; les empreintes, le sceau et la révocation sont vérifiés par le cœur du serveur.
- **Où est le cœur** : `coreElsewhere()` (`src/lib/plugins-view.svelte.ts`) : la page servie (`poste().kind === 'browser'`) ou la fenêtre sur un serveur (`onServer()`, ESC-538).
- **« Depuis un dossier… »** y ouvre l'étape `folder` de la fenêtre d'installation (« Installer depuis un dossier du serveur ») : `ServerFolders` (`fs_browse`) et un champ du chemin ; « Lire le plugin » appelle `plugin_inspect_folder` sur ce chemin. `poste().pick` n'est jamais appelé. `ServerFolders` ne met plus « <nom> : » devant le chemin quand la page n'a pas de nom de serveur (le navigateur).
- **« Charger un dossier… »** (`plugin_inspect_dev`) y est refusé en toast (`plugins.devAway.browser` ou `.server`), sans appel au cœur. Le serveur sert toujours la commande : le refus est de l'interface (la décision dit pourquoi).
- **`escouade://`** : `app.takeLinks()` ne demande rien dans le navigateur. La page d'un plugin du store (`store/app/components/StorePlugin.vue`) a « Copier l'identifiant » et dit d'installer depuis la vue Plugins du serveur.
- **Les liens** : `browserPoste.openUrl` (`src/lib/poste/browser.ts`, `openLink`, `openableLink`) ouvre un lien `http(s)` seul, par `window.open(href, '_blank', 'noopener,noreferrer')` ; tout autre schéma est une `PosteRefusal('opener')` dite en toast (`openOutside` de `poste/say.ts`). Les boutons de la page d'un plugin et du store passent déjà par elle. Le reste de la page passe par `openInTab` de BC-3 (ESC-714), qui ouvre aussi `mailto` et `tel`.
- **Les essais** : Vitest (`src/components/plugins/browser.test.ts` : la tuile du rail et la vue, le store et un dépôt git par les commandes servies, « Depuis un dossier » par `fs_browse` puis `plugin_inspect_folder`, un chemin tapé et un refus du cœur, le mode développement refusé, `deep_links_take` jamais demandé, un lien en `noopener,noreferrer` ; `src/lib/poste/poste.test.ts` : les schémas refusés) ; l'e2e du store (`store/tests/e2e/catalog.spec.ts`, « Copier l'identifiant »).
- **L'essai** (2026-12-03, Ubuntu de WSL, build de debug avec la page) : `escouade-server --browser` sur un dossier neuf, la page dans Chromium (Playwright, 1280 × 800, profil persistant). Appairée, un projet créé sur un dossier du serveur, la tuile Plugins ouvre la vue ; **Prime Agent (`dev.escouade.prime-agent`) installé depuis le store** (« Vérifié par Escouade », « Signature : vérifiée ici, par l'app », 24 → 25 installés, son dossier dans les données du serveur). « Depuis un dossier… » montre `/home/…/projets` du serveur ; un dossier choisi est lu par le cœur, qui applique ses règles (`dev.escouade.*` réservé, puis « N'installer que des versions vérifiées »). « Charger un dossier… » dit son refus ; « Signaler sur le store » ouvre un onglet avec `window.opener` nul et `document.referrer` vide. Le journal du serveur n'a ni `plugin_inspect_dev` ni `deep_links_take`.

### Le client navigateur, BC-7 (ESC-717, 2026-12-04) : l'e2e du navigateur contre `escouade-server --browser`

L'étude est [`BROWSER-CLIENT-STUDY.md`](BROWSER-CLIENT-STUDY.md), §§ 6 à 9. Rien du fork d'OshOEz n'est repris, ni de ses tests.

- **La suite** : `playwright.browser.config.ts`, lancée par `npm run test:browser` (un spec : `npm run test:browser -- tests/browser/<spec>.spec.ts`). Six projets : Chromium (Chromium lui-même en headless, `channel: 'chromium'` : le headless shell refuse toute notification) et Firefox, chacun à 1440 × 900 (la fenêtre de l'app), 1024 × 728 (le runner de la CI) et 1028 × 779 ; `ESCOUADE_BROWSER_E2E_ONLY=chromium` (ou `firefox`) n'en lance qu'un. Avant : `npm run build:web`, `sh scripts/plugins-wasm.sh claude`, puis `(cd src-tauri && ESCOUADE_WEB_DIST=dist-web cargo build --bin escouade-server)` ; `ESCOUADE_E2E_SERVER` désigne un autre programme (celui de WSL), `ESCOUADE_PORT_BASE` les ports du worktree (le serveur sur base + 7, la redirection sur base + 8, une page du test sur base + 9).
- **Le harnais** (`tests/browser/harness.ts`) : chaque test lance son `escouade-server --browser` (`ESCOUADE_SERVER_BROWSER=1`) sur un dossier neuf, avec le faux `claude` et les réglages des e2e du téléphone (`prepareServer`), puis ouvre la page par une redirection locale en Node (`forward` de `tests/e2e/server.ts`, octet pour octet : l'`Origin` de la page est celle de la redirection, comme par `ssh -L`), que le test coupe (`cut`) et rétablit sur le même port (`restore`). Un client de l'API à jeton pose ce que le test veut sur le serveur (un projet, un agent). Un script d'initialisation (`watchPage`) note les trames texte envoyées par la page, chaque `Notification` faite, et répond `document.hasFocus()` à la place du navigateur. `__escouadeReadTerminals` fait exposer à la page servie ce que montre chaque terminal (`src/lib/terminals.ts`, comme `__ESCOUADE_REMOTE__` pour la fenêtre) : un script de la page n'y gagne rien qu'il ne puisse déjà lire ou taper dans un terminal.
- **Les parcours** : `pairing.spec.ts` (un code faux refusé, l'appairage par `escouade-server pair`, la clé P-256 d'IndexedDB `extractable: false` et `exportKey` refusé dans la page, ni cookie ni rien de l'appareil dans `localStorage` ou `sessionStorage`, la page rechargée qui se reconnecte par sa clé ; `devices revoke` qui ramène à l'appairage avec la trace, un nouvel appairage, puis « Oublier ce serveur » qui révoque l'appareil et efface sa clé) ; `agent.spec.ts` (« Nouveau projet » sur un dossier du serveur, un agent du faux `claude` et sa réponse, un fichier joint par le sélecteur du navigateur et lu par l'agent ; les fichiers d'un agent : l'image dans la visionneuse, le PDF dans l'éditeur, le script et la page HTML avec « Télécharger » seul et la mise en garde, téléchargés intacts, la page jamais naviguée, aucun onglet ouvert, son script jamais lancé) ; `cut.spec.ts` (la redirection coupée pendant qu'un terminal écrit 400 lignes : la bande, puis la reprise sans ligne perdue ni en double) ; `alerts.spec.ts` (la permission accordée au contexte, aucune notification onglet regardé, une à la fin d'un tour onglet non regardé, son clic rendu au serveur par `host_notification_click` ; un lien d'un agent ouvert dans un onglet sans `Referer` ni `opener`, vu par un petit serveur du test sous un nom, `liens.escouade.test`, que les deux navigateurs résolvent vers la boucle) ; `store.spec.ts` (Règles de l'équipe installé depuis le faux store des tests, son sceau vérifié par le cœur du serveur, le plugin dans ses données) ; `refusals.spec.ts` (une page d'un autre port qui ouvre la WebSocket du serveur : jamais ouverte ; la page du serveur l'ouvre).
- **Navigateur éteint** : l'étude disait « `/` répond 404 ». Le serveur ne lit rien avant tungstenite (BC-1) : une requête de page du navigateur n'a **aucune réponse** (Chromium : `ERR_EMPTY_RESPONSE`), une requête de WebSocket sur `/` a 404, sur `/remote` avec l'`Origin` de la page 403. Le test vérifie ces trois-là, et que le client à jeton parle encore au serveur.
- **Ce que l'e2e a trouvé, corrigé** : dans la page, une page HTML ou un SVG reçu n'avait la mise en garde qu'**après** son téléchargement (le cœur ne les compte pas parmi ses programmes, `sentfiles::RUNNABLE` ; seuls les octets lus par `kindOfBytes` les marquaient). `SentFiles` les reconnaît maintenant aussi à leur nom (`opensOutside` de `lib/runnable.ts`) ; `components/browser/moves.test.ts` les donne comme le cœur les dit (`runnable: false`). Sous Linux, `endServer` de `tests/e2e/server.ts` n'arrêtait pas le serveur (`taskkill` seul) : il envoie maintenant `SIGTERM`, puis `SIGKILL` après 30 s. Le faux `claude` envoie une page HTML avec `[html]`.
- **La CI** : le job « Browser client (Linux, Chromium and Firefox) » (`browser-e2e`, à côté des autres, après `escouade-js`) : `npm ci` (avec `apps/mobile`, dont la PWA est dans la page), `npm run build:web`, `plugins-wasm.sh claude`, `escouade-server` sans le bureau avec la page, `playwright install --with-deps chromium firefox`, puis la suite ; les traces en artefact.
- **Les essais** (2026-12-04) : toute la suite, un spec à la fois, dans les six projets : sous Windows contre le serveur de Windows (60 tests, environ 20 min, sur une machine chargée de deux compilations), puis dans l'Ubuntu de WSL contre le serveur de Linux construit sans le bureau (60 tests, 11 min 30 : pairing 1 min 44, agent 2 min 13, coupure 3 min 20, alertes 1 min 23, store 1 min 24, refus 1 min 23). Dans WSL, sans sudo : Node 22 dans `~`, `libnss3` et `libnspr4` tirés par `apt-get download` dans un dossier à part (`LD_LIBRARY_PATH`), `libclang` de même pour whisper-rs, et `CMAKE=/usr/bin/cmake` (le `~/.cargo/config.toml` de Windows, lu par cargo depuis `/mnt/c`, désigne le cmake de Windows).

### Le client navigateur, BC9-04 (ESC-74, 2026-12-05) : seuls les échecs qui devinent un secret ferment l'appairage

Constat BC9-04 de la revue de sécurité du client navigateur (ESC-720, basse). Un refus d'`Origin` ou de `Host` comptait comme une poignée de main ratée de sa source, qu'il vienne d'une requête de la page (`page_request`) ou d'une WebSocket refusée par `guard` ; au-delà de 20 dans la minute, `failing` refusait les codes d'appairage de la source (`wait`). Par `ssh -L`, toutes les connexions ont une seule source (127.0.0.1 de sshd) : une page d'une autre origine, ouverte dans le même navigateur, ouvrait 21 WebSocket vers le port de la page, et l'appairage depuis la vraie page (ou depuis le poste par le même tunnel) disait « Trop d'essais faux… » tant qu'elle continuait. Prouvé dans Chromium ; Firefox retarde les WebSocket refusées et n'atteignait pas le seuil en une minute.

- **Ce qui compte** (`RemoteApi::failed`) : ce qui devine un secret. Un code faux, ou d'un appareil révoqué depuis (`pair`) ; une preuve fausse d'un navigateur (`prove` : appareil inconnu, autre origine que son appairage, autre défi, autre clé, défi sans réponse) ; un jeton faux (la poignée de main, `unpair`, `update_server`, le jeton par le pair du tunnel d'un autre appareil) ; une clé de téléphone ou de navigateur illisible.
- **Ce qui ne compte pas**, et reste dans le journal : un refus d'`Origin` ou de `Host` (de la page ou de la WebSocket), une requête illisible ou d'une tête trop longue, une autre méthode, une connexion qui ne dit rien à temps ou ne fait pas de WebSocket, un premier message d'une autre forme. Aucun plafond à part : ces refus ne ferment rien, et le journal tourne (`app.log`, `app.old.log`).
- **Ce qui reste borné** : les sources gardées (`MAX_SOURCES`, 4096), les échecs d'une source (20 par minute), les codes faux de chaque portée (120 par minute, la boucle locale à part, SR1-04).
- **Les essais** : Rust (`remoteapi_tests::refusals_that_guess_no_secret_never_shut_the_pairing` : par source unique, 21 WebSocket d'une `Origin` d'un autre port (403), autant de requêtes de la page au `Host` d'ailleurs, d'une autre forme, illisibles ou en `POST`, et de premiers messages d'une autre forme ; puis l'appairage d'un navigateur depuis la page passe ; puis 21 codes faux, et le bon est refusé `wait`, le code attendant toujours) ; e2e du navigateur (`tests/browser/refusals.spec.ts` : une page d'un autre port ouvre 21 WebSocket et 21 requêtes vers le port de la page, toutes refusées, puis la page s'appaire, dans Chromium et Firefox, Firefox sans son délai entre WebSocket refusées, `network.websocket.delay-failed-reconnects`).

### L'app du téléphone en PWA (ESC-5, 2026-11-29) : servie par `escouade-server` sur son origine, installable, hors ligne

La demande : « sortir l'App en pwa, proposer de l'installer, qu'elle fonctionne en offline et ait les mêmes fonctionnalités que l'App sur les stores ». La spec le décrit (« Le mode serveur › L'app du téléphone en PWA ») ; la décision proposée est `la-pwa-du-telephone-vit-sur-l-origine-du`.

- **Où elle vit** : sur **le serveur de l'utilisateur**, à `/m/` de la page de BC-1 (`escouade-server --browser`), donc sur son origine (`https://<son domaine>` derrière un proxy TLS déclaré par `--allow-host`, ou `http://localhost:<port>` par le tunnel SSH). **Jamais sur un domaine d'Escouade** (`mobile.escouade.dev`) : la clé de l'appareil est liée à l'origine de la page (BC-2), et un domaine commun ferait d'un seul site la clé de tous les serveurs. `/m/` plutôt qu'un choix d'après l'écran : une adresse fixe à installer, une portée de service worker qui n'englobe jamais la page de `/`.
- **La build** (`npm run build:web`, qui enchaîne `npm run build:pwa`) : `apps/mobile` en `vite build --mode pwa` (`apps/mobile/vite.config.ts`, `apps/mobile/pwa/build.ts`), `base: /m/`, vers `dist-web/m/`, avec les bouchons de Tauri de BC-1 et le refus d'un paquet qui garde l'IPC de Tauri. `index.html` y perd sa politique en `<meta>` (le serveur donne la sienne par ses en-têtes) et prend le `<style>` du nonce, le manifeste, les icônes, la couleur des barres. Les icônes (`apps/mobile/pwa/icons/`, 192, 512, masquable 512, 180 d'iOS) sont tirées du logo par `node apps/mobile/scripts/icons.mjs --pwa`. Le paquet ajoute environ 1,9 Mo compressés au binaire (4,5 Mo de fichiers, dont pdf.js). `release.yml` installe les paquets de `apps/mobile` avant `build:web`.
- **Le service** (`remoteapi/page.rs`) : `GET /m/` sert `m/index.html` (nonce propre à la réponse, sans la marque de la page de `/` : l'app se sait PWA par sa build, `import.meta.env.ESCOUADE_PWA`) ; `/m` répond `308` vers `/m/` ; `/m/index.html` n'est pas une autre adresse (404). Ses fichiers comme ceux de la page (`m/assets/` immuable). `manifest.webmanifest` en `application/manifest+json`.
- **Sa politique** : celle de BC-1, sauf `worker-src`, réduit pour les pages de `/m/` à `<origine>/m/sw.js <origine>/m/assets/` (le service worker d'Escouade, et le worker de pdf.js de l'app) ; jamais `blob:`. La page de `/` garde `worker-src 'self' blob:` de la fenêtre.
- **Un seul service worker sur l'origine** (concilié avec la revue de sécurité de BC-2) : une requête `Service-Worker: script` de **`/m/sw.js` exactement** (ni requête, ni autre graphie) reçoit le script du binaire (`no-cache`, `Service-Worker-Allowed: /m/`, sa portée et pas plus large) ; **toute autre** reçoit `SERVICE_WORKER_GONE` comme avant, qui se met à sa place, se désinscrit et recharge ses fenêtres. Une page sans l'app n'a aucun service worker. Côté pages, `dropForeignWorkers` (`src/lib/service-worker.ts`) désinscrit au démarrage toute inscription qui n'est pas celle d'Escouade (portée `<origine>/m/` et chacun de ses scripts `<origine>/m/sw.js`) : la page de `/` (`dropServiceWorkers` de BC-2, **seul changement au code d'ESC-711** : elle gardait aucune inscription, elle garde celle d'Escouade) et la PWA avant d'inscrire la sienne (`apps/mobile/src/lib/pwa/shell.ts`, seul module qui inscrit un service worker ; `transport-only.test.ts` le vérifie).
- **Ce que garde le service worker** (`apps/mobile/pwa/sw.js`, la liste et la version écrites par la build) : la coquille seule, la page `/m/` (demandée au réseau d'abord, sa copie servie hors ligne), les scripts, styles, polices, icônes et le manifeste (de sa copie) ; pas pdf.js (un PDF se lit au serveur). Il ne répond jamais à `/`, ni à une autre origine, une requête avec paramètres, une autre méthode, ni à l'API : l'app parle au serveur par `/remote`, une WebSocket, qu'un service worker ne voit pas. Le dernier état connu hors ligne est celui que l'app garde déjà (M13, `kept.ts` : le dernier aperçu de chaque espace, sans ce que demande un agent).
- **L'appareil** (`apps/mobile/src/lib/pwa/client.svelte.ts`) : l'identité de BC-2 (`poste/identity.ts`), gardée sous la clé `phone` d'IndexedDB (`keyStore('phone')`), à part de celle de la page de `/` (`this`) ; un seul espace, le serveur, par `RemoteTransport` sur `ws(s)://<origine>/remote` (`PairedSpace.device`, la preuve liée à l'origine). Appairage `{"t":"pair", …, "publicKey", "browser", "scope":"phone"}` : **la portée d'un téléphone**, comme l'app des stores (`proto::ToServer::Pair.scope`, `Devices::add_browser(…, scope)` ; sans `scope`, une page reste un poste ; jamais plus que le code). Révoqué : la clé effacée et l'appairage de nouveau ; une autre version : un rechargement par version du serveur ; « Oublier ce serveur » dans la feuille du « + ».
- **Le verrou** (`apps/mobile/src/lib/pwa/webauthn.ts`, branché dans `lock.ts` à la place du côté web du plugin, qui dirait toujours oui) : WebAuthn avec l'authentificateur du téléphone (`authenticatorAttachment: "platform"`, `userVerification: "required"`), une clé faite au premier geste puis demandée à chaque geste qui fait agir un agent (les mêmes que M3). La page vérifie l'empreinte du `rpId` et les drapeaux « présent » et « vérifié » de `authenticatorData` ; sans eux, rien ne part. C'est un verrou du geste sur ce téléphone, comme celui des stores, pas une preuve pour le serveur. Sans authentificateur (ou à une adresse IP : WebAuthn ne prend qu'un nom, d'où `localhost` par le tunnel), les gestes qui en ont besoin sont refusés, et une bande le dit.
- **Hors ligne** : la bande « Hors ligne · le dernier état connu, en lecture seule » ; un geste y est refusé tout de suite (`SpacesOptions.offlineReadOnly`) au lieu d'attendre.
- **Installer** (`pwa/install.svelte.ts`) : « Installer l'app » quand le navigateur l'offre (`beforeinstallprompt`, Android) ; sous iOS, la note « Partager › Sur l'écran d'accueil » ; rien une fois installée (`display-mode: standalone`). Sur l'écran d'appairage et dans la feuille du « + ».
- **Ce qui reste à l'app des stores**, dit dans la page (« Ce qui reste à l'app des stores ») et la doc : les notifications (faites par Web Push dans ESC-6, ci-dessous ; sur iPhone, l'app installée seulement), le tunnel WireGuard (la PWA veut un domaine en TLS), la dictée (la PWA n'a que celle du clavier, jamais la reconnaissance du navigateur qui envoie le son ailleurs : le micro de l'app est masqué, `dictate()` ne fait rien, et la `Permissions-Policy` ferme le micro), le Keystore ou la Secure Enclave (la clé est celle du navigateur, non extractible).
- **Les essais** : Rust (`remoteapi_tests` : les routes et en-têtes de `/m/`, `worker-src`, le manifeste ; le seul service worker servi et tout autre qui se désinscrit ; l'appairage à portée de téléphone, servi pour ses commandes, refusé pour celles d'un poste) ; Vitest (`apps/mobile/src/lib/pwa/` : le manifeste et les icônes, la page, le service worker exécuté dans un bac à sable, l'inscription, l'installation, le verrou WebAuthn simulé, le client ; `browser-client.test.ts` : la page de `/` garde l'inscription d'Escouade) ; e2e `apps/mobile/e2e/pwa.spec.ts` (`-c apps/mobile/e2e/pwa.config.ts`, 360 × 780 Android et 430 × 932 iPhone, contre un `escouade-server --browser` construit avec `ESCOUADE_WEB_DIST=dist-web`) : appairage par clé à portée de téléphone sans jeton dans la page, installation proposée, le seul service worker, rechargement hors ligne sur la coquille, une autorisation refusée sans vérification puis répondue après le verrou (l'authentificateur virtuel de Chromium).

### Les notifications de la PWA par Web Push (ESC-6, 2026-12-03)

La PWA d'ESC-5 n'avait pas de notifications. Elle les a par Web Push, sans rien relâcher de M5 : le serveur envoie lui-même, sans le relais de l'éditeur, au service de push du navigateur, qui ne voit qu'un réveil chiffré. La spec le décrit (« Le mode serveur › L'app du téléphone en PWA », point « Les notifications par Web Push »).

- **Le serveur** (`src-tauri/src/webpush.rs`) : `Vapid` (ECDSA P-256 ; `ensure` au démarrage d'`escouade-server`, gardée sous `remote-vapid-key` dans le fichier de secrets ; son `Debug` ne dit que la moitié publique), `encrypt_with` (RFC 8291 : ECDH par `p256` avec une clé éphémère, HKDF et AES-128-GCM par `ring`, un seul enregistrement de 4 096 octets, délimiteur 2), `known_service` (`https`, port 443, ni utilisateur ni IP, `fcm.googleapis.com`, `updates.push.services.mozilla.com`, `*.push.apple.com`), `Subscription::check` (un point de P-256, 16 octets d'`auth`), `notice_of` (M5 : la sorte, « projet · agent », la cible par identifiants ; « Un agent attend » sous `servers.contentlessNotifications` ; rien pour les nouvelles d'un hébergeur de code), `request` (RFC 8030 : `TTL` 24 h, `Urgency` haute pour une question, `Authorization: vapid t=…, k=…`, `Content-Encoding: aes128gcm`), `send_all` (un client sans redirection, 404 et 410 effacent l'abonnement, l'endpoint jamais au journal). `Core::alert` appelle `web_push` quand la sorte est voulue (« Me prévenir pour ») : rien n'est lu ni fait tant qu'aucun appareil de navigateur n'est abonné.
- **L'abonnement** : gardé sous l'entrée de push de l'appareil (`devices::push_entry`, déjà effacée à la révocation depuis ESC-570), `kind: "web"`. Un par appareil ; le même endpoint pris par un autre appareil quitte le premier. Commandes servies au téléphone (`remoteapi/list.rs`) : `push_web_state` (la clé publique, l'abonnement gardé), `push_web_subscribe`, `push_web_unsubscribe` ; `web_push_caller` refuse la fenêtre et un appareil à jeton.
- **La page** (`apps/mobile/src/lib/pwa/push.svelte.ts`, `components/pwa/PwaNotifications.svelte` dans la feuille du « + ») : la permission demandée au seul geste, puis `pushManager.subscribe({ userVisibleOnly: true, applicationServerKey })` ; un abonnement fait sous une autre clé est refait ; refusé par le serveur, le navigateur se désabonne. Sur iPhone hors de l'app installée (`display-mode: standalone`), la carte dit d'installer l'app (iOS 16.4 ou plus). « Couper », « Oublier ce serveur » et la révocation (refus `token`) désabonnent le navigateur.
- **Le service worker** (`apps/mobile/pwa/sw.js`) : `push` montre le titre et le corps bornés (« Escouade » pour un push illisible), l'icône de l'app, un `tag` par agent ; `notificationclick` met au premier plan l'app ouverte (`postMessage({ escouade: 'open', target })`, suivi par `followNotices`) ou ouvre `/m/#agent/<projet>/<agent>` ou `/m/#kanban` (`talkOf` dans `nav.svelte.ts`). Une cible faite d'autre chose que d'identifiants est ignorée.
- **Pourquoi pas le scellement de § 3.13** : l'appareil d'un navigateur n'a pas de clé d'appairage partagée avec le serveur (seulement sa clé de signature) ; le chiffrement de RFC 8291, fait pour ce navigateur seul, tient le même rôle face au service de push.
- **Les essais** : Rust (`webpush_tests.rs` : le message de l'annexe A de RFC 8291 à l'octet près, le déchiffrement comme le navigateur, le JWT VAPID vérifié par sa clé et refusé par une autre, la clé faite une fois et absente du `Debug`, les services connus et quatorze adresses refusées, l'abonnement lié à l'appareil, un par appareil, effacé à la révocation, une requête chiffrée et signée sans un mot en clair, un abonnement gardé vers une adresse inconnue effacé sans envoi) ; Vitest (`push.test.ts` : rien avant le geste, l'abonnement et la clé, le refus, la clé changée, couper, oublier, iOS ; `build.test.ts` : `push` et `notificationclick` dans le bac à sable ; `nav.test.ts`) ; e2e (`pwa.spec.ts`, « its notifications by Web Push ») : la note d'iOS ; sous Android, la clé VAPID dans les secrets et pas au journal, l'abonnement après le geste et la permission, gardé par le serveur et relu après rechargement, un push remis par Chromium (`ServiceWorker.deliverPushMessage`) que le seul service worker demande à montrer, puis la révocation qui l'efface. **Limites** : le Chromium de Playwright n'a pas de clé du service de push de Google ; l'e2e remplace donc `PushManager` par un abonnement fait dans la page (une vraie clé P-256), et la permission de la page par celle d'un navigateur neuf (`default`, accordée à la demande : Chromium sans tête répond `denied`). Chromium sans tête refuse aussi toute notification, quelle que soit sa permission : l'e2e enregistre dans le worker ce qu'il demande à `showNotification`, et l'affichage est couvert par Vitest. Le toucher d'une notification n'est pas simulable par Playwright : Vitest le couvre. La remise réelle (FCM, Mozilla, Apple sur un iPhone) est l'essai de l'utilisateur.


## Le téléphone

Il repose sur la même fondation : l'API distante du cœur, servie dans un tunnel. Il vise le PC ou un serveur. Le tout se fait sans service tiers ni abonnement, avec une configuration réduite à une redirection de port dans la box et un QR code à scanner.

### Le tunnel côté cœur, MO-2 (ESC-567, 2026-11-21)

La spec le décrit (« Escouade à distance › Le tunnel du téléphone »). Le côté téléphone (l'app, sa clé, le QR code de l'appairage) est MO-3 et MO-4 (`MOBILE.md` § 8).

- **Le pair WireGuard** (`src-tauri/src/phone/stack.rs`) : `boringtun` (le protocole seul, sans sa feature `device` : ni TUN ni pilote) sur une socket UDP du process, et `smoltcp` (une pile TCP/IP à Escouade, `medium-ip`, IPv4) dans le tunnel. Une seule tâche tient la socket, les sessions et la pile. Le cœur est `10.77.0.1/24`, chaque téléphone une adresse de `10.77.0.2` à `.254` (son `AllowedIPs`, la seule d'où ses paquets sont pris). Une poignée de main d'une clé inconnue est jetée sans réponse et comptée ; un datagramme qui n'est pas WireGuard aussi ; sous charge, les cookies de WireGuard (le `RateLimiter` de boringtun, partagé). Les octets d'une connexion attendent dans deux canaux bornés (32 morceaux de 16 Ko) : un lecteur lent retient l'écrivain par la fenêtre de TCP. 64 connexions à la fois, **16 au plus par pair** (`PEER_CONNECTIONS`, ESC-951) : un pair qui ouvre tout ce qu'il peut, le téléphone lui-même ou qui tiendrait sa clé, ne prend pas la place des autres téléphones.
- **L'API dans le tunnel seulement** : la pile écoute `10.77.0.1:80` et remet chaque connexion à l'API (`RemoteApi::serve_stream`, `Via::Tunnel`). Sur le poste, l'API n'a alors aucune socket à elle (`Listen::Nothing`) : elle n'est sur aucune adresse de la machine. Dans le tunnel, le `Host` doit être l'adresse du tunnel ou celle du bouclage (ESC-97 : le proxy local de l'app mobile jusqu'à sa 1.0 gardait `Host: 127.0.0.1:<port>` de sa WebView ; ce n'est pas une porte de DNS rebinding, une page rebondie envoie son propre nom, et le proxy ne laisse rien passer sans le secret de la session ; il écrit depuis le `Host` de l'API visée), l'`Origin` celle de la fenêtre ou de Capacitor (`capacitor://localhost`, `https://localhost`, `http://localhost`, refusées sur le bouclage), et le jeton d'appareil reste demandé. Un pair appairé comme un appareil (un `pair` passé par lui) ne prend plus que le jeton de cet appareil ; l'appareil révoqué emporte son pair.
- **Ce qui est gardé** (`phone.json` dans le dossier des données, lisible du seul propriétaire) : allumé ou non, le port (51820 par défaut), Tailscale ou non, les pairs (nom, clé publique, adresse, appareil), l'adresse publique vue et quand elle a changé. La clé privée du tunnel est au trousseau (`phone-tunnel-key`), dans le fichier des secrets sur un serveur, dans `phone.json` quand le trousseau la refuse.
- **La box** (`phone/nat.rs`) : l'adresse de la machine sur son réseau (la route, sans rien envoyer), une IPv6 globale ; UPnP (`igd-next`) puis NAT-PMP (écrit à la main, RFC 6886 : la passerelle UPnP, sinon le `.1` du réseau) ouvrent le port UDP pour une heure, renouvelé toutes les cinq minutes avec le regard sur le réseau, retiré à l'extinction ; l'adresse de la box sur Internet (UPnP, NAT-PMP) ; l'adresse vue de dehors par STUN (`stun.cloudflare.com`, puis `stun.l.google.com` : une requête de liaison, rien d'autre ne part). Un CGNAT (ou une double box) quand l'adresse de la box est partagée (100.64.0.0/10) ou privée, ou n'est pas l'adresse publique ; une machine sur Internet elle-même (un VPS) quand l'adresse publique est la sienne. Jamais de demande à la box sur un serveur (son pare-feu).
- **L'adresse publique relue** toutes les cinq minutes : un changement est gardé et dit (« Changée le … (avant : …) »), pour les téléphones appairés avant.
- **Tailscale** (`phone/tailscale.rs`) : sa commande (`tailscale ip -4`, `status --json` pour le nom MagicDNS), là où il s'installe ou dans le `PATH`, sinon la route vers 100.100.100.100. Trouvé, et « Servir aussi sur l'adresse Tailscale » allumé (par défaut), l'API est servie en TCP sur l'adresse Tailscale de la machine et le port du tunnel, pour une machine du tailnet seulement (100.64.0.0/10, `fd7a:115c:a1e0::/48`), le jeton d'appareil demandé.
- **La stratégie** : `servers.phone` à `false` (liste unique d'`escouade-policy` : ADMX/ADML, profil macOS, schéma Linux), ou `servers.remoteApi` à `false`, interdisent le tunnel : refusé à l'allumage, éteint aussitôt quand la stratégie arrive (`apply_locks`) et revu toutes les deux secondes, rallumé quand elle part.
- **Réglages › Téléphone** (`PhonePage.svelte`) : l'accès, le port, l'état du tunnel et l'adresse de l'API dedans, la box (ouvert par UPnP ou NAT-PMP, ou le geste à faire avec l'adresse de la machine, ce que la box a répondu), un CGNAT et ses issues, l'IPv6, l'adresse publique et son changement, Tailscale, les téléphones (leur dernière poignée de main, « Retirer »), et sous « Avancé » la clé publique et « Changer la clé du tunnel ». La même page dans un espace serveur agit sur le cœur du serveur (les commandes sont servies) et dit son pare-feu au lieu d'une box.
- **`escouade-server phone`** : `status`, `on [PORT]`, `off`, `add NOM [--endpoint HÔTE]` (la config WireGuard du téléphone et son QR code dans le terminal, pour l'app WireGuard officielle, en attendant l'appairage de MO-4 : sa clé privée n'est gardée nulle part), `remove ID`. Le serveur qui tourne relit `phone.json` dans les deux secondes. Une page ouverte dans le tunnel qui n'est pas une WebSocket est dite dans son journal.
- **Les essais** : Rust (`phone_tests` : la poignée de main et l'API jointe dans le tunnel par un pair WireGuard de test écrit avec la même pile, rien hors du tunnel ni d'autre `Host` ou `Origin` dedans, une clé inconnue sans réponse, un pair retiré, la clé tournée, un pair lié à son appareil et emporté par sa révocation, la box et l'adresse publique relue par une fausse box NAT-PMP et un faux STUN sur le bouclage, la stratégie qui coupe, Tailscale, un port pris, 2 Mo dans chaque sens, `escouade-server phone add` repris par le cœur qui tourne) ; Vitest (`PhonePage.test.ts`) ; e2e (`phone.spec.ts`, avec la fausse box). Aucun essai n'atteint la box de l'utilisateur : les e2e ont `ESCOUADE_PHONE_NET=off` (ou une fausse box, `fake;natpmp=…;stun=…;local=…`), lu en build de développement seulement.
- **Pas encore** : l'essai réel en 4G (« L'ordre proposé », 1 : un geste de l'utilisateur, déposé dans « À toi ») ; le côté téléphone (MO-3) ; un nom DynDNS donné à la place de l'adresse publique ; le pare-feu IPv6 de la box ouvert par UPnP (pinhole) ; empêcher la veille du poste tant que l'accès est allumé.

### L'appairage et la révocation, MO-4 (ESC-570, 2026-11-27)

- **Le QR code** (`Phone::pair_qr`, la commande `phone_pair_qr`, `escouade-server pair --qr [--endpoint HÔTE]`) : une paire de clés faite pour le téléphone, son pair ajouté aussitôt mais **en attente** (`pendingUntil`, les dix minutes du code), et un code d'appairage de la portée `phone` qui le nomme (`remote-pairing.json` : `scope`, `peer`, le hash du code). Le QR porte `{ escouade: "pair/1", name, here, version, code, expiresAt, tunnel: { privateKey, peerPublicKey, endpoint, address, api } }` ; la fenêtre n'en reçoit que le SVG, le code et sa fin, jamais le texte. Un nouveau QR prend la place du précédent et retire son pair en attente ; un pair dont le code a fini sans servir part (la veille de deux secondes, `drop_expired`). Appairé par lui, le pair est à l'appareil né (`paired`) et n'attend plus.
- **Le code à 8 caractères** est celui du QR, écrit à côté. Tapé sur le téléphone, il va avec l'adresse d'un espace joint **sans** le tunnel WireGuard (son adresse Tailscale) : le natif ouvre le même proxy local vers cette adresse (`MobileDirect`), qui y écrit le jeton de même.
- **La révocation** (`remote_device_revoke`, « Retirer » de Réglages › Téléphone, `devices revoke`) retire le jeton, la clé de l'appairage (`remote-device-key-<id>`) et l'inscription au push (`remote-device-push-<id>`, que MO-6 écrira), et le pair WireGuard aussitôt (`Phone::drop_revoked`) ; les connexions de l'appareil se ferment dans les deux secondes, quelle que soit la relecture du fichier qui a vu la révocation la première (`sync_devices` regarde toujours chaque connexion).

### Escouade en voiture, le cœur, CAR-1 (ESC-723, 2026-12-03)

La part du cœur d'un « WhatsApp » des agents (`docs/CAR.md` § 5 à 8, spec « Escouade en voiture ») ; `src-tauri/src/car.rs`. Ni la voix (CAR-3) ni le natif (CAR-4, CAR-5) : ce que le cœur sait et refuse. Rien ne se voit encore sans le natif, sinon la mention « Dicté en voiture » d'un message qui en vient.

- **`origin`** (`typed`, `dictated`, `car`) sur `send_message` et `overseer_send` (qui garde `said` pour la fenêtre), posé par l'appelant, jamais lu dans le texte. Le cœur le garde : l'`origin` de l'élément de la conversation (« Dicté en voiture », « Dicté » sous la bulle, sur le poste comme sur le téléphone) et celui du message de l'Overseer (`UserMessage::origin`, « dicté en voiture » dans son en-tête et sur son écran). Un appareil qui a dit conduire envoie « de la voiture » quoi qu'il dise. Un message `car` finit par la consigne de la voiture, dans le même `<escouade-voice>` que celle de la conversation vocale (§ 6.1).
- **`device_car_state`** (portée `phone`, `driving: true|false`) : l'appareil de la connexion, jamais un argument ; en mémoire (`car::Drives`), éteint seul après 15 minutes sans nouvelle (le natif le redit toutes les 10 minutes).
- **`car_agents`** (portée `phone`), un carnet de contacts (règle de l'utilisateur, 2026-12-08, ESC-727) : l'Overseer en tête quand il est allumé ; puis le chef d'escouade de chaque projet (`chef: true`) ; puis tous les autres agents non archivés, quel que soit leur état ou leur ticket : ceux qui t'attendent (`waiting`), ceux qui travaillent (`working`), puis ceux au repos (`ready` : finis, arrêtés, en erreur), le plus récent d'abord dans chaque groupe ; jamais ceux d'un projet privé ; 12 lignes ; une ligne : `id`, `name`, `project`, `state`, `overseer`, `chef`. `servers.aggregateView` à `false` : `countsOnly` et les nombres seuls (`waiting`, `working`, sans les agents d'un ticket « À tester », « En revue » ou « Terminé »).
- **Aucun feu vert depuis la voiture** (§ 7.2), tenu en deux endroits :
  - **un tour né d'un message `car`** (`AgentMeta::car`, posé avant la remise du message, ôté par un message de l'utilisateur qui n'en vient pas ; passé à l'agent à qui ce tour écrit, par `send_message` ou un message de l'Overseer) se voit refuser avant leur exécution les outils de `car::GREEN_LIGHTS` (`answer_permission` sauf `deny`, `approve_ticket`, `start_ticket`, `resume_ticket`, `move_ticket`, `create_agent`, `add_directive`, `answer_ask`, les suppressions, `share_docs`, `set_board`, les tâches programmées…), avec « Depuis la voiture : déposé dans À toi » ; la demande est déposée dans la boîte (un « oui ou non » de l'agent, sa réponse lui revient). `add_directive` refuse aussi, à tout moment, une consigne tirée d'un message `car` ;
  - **un appareil qui conduit** se voit refuser `answer_permission` (sauf `deny`), `ticket_start`, `ticket_resume`, `ticket_approve`, `agent_launch`, le « oui » d'une demande `confirm` ou d'un feu vert de la boîte, et les gestes de `inbox_view_act` autres que refuser, répondre à une question, renvoyer, annuler (`Core::car_gate`).
- **Un agent en Bypass** ne reçoit aucun message `car` : il attend dans « À toi » (une demande « à répondre » qui le cite, le message proposé en réponse), et l'appelant reçoit « Il agit sans te demander : je te le garde pour le téléphone. ». Un agent en Auto (le défaut) le reçoit ; ses demandes d'autorisation ne se répondent jamais depuis la voiture (règle du chef, ESC-723).
- **`servers.carMode`** (stratégie nouvelle, C5) : vrai par défaut, faux sous `servers.contentlessNotifications` ; à faux, `car_agents` et un message `car` (à un agent ou à l'Overseer) sont refusés. `voice.dictation` coupée refuse le message `car` (l'appel), pas la liste.
- **`ear_text()`** (§ 6.2) et la phrase d'un agent qui demande (`asking_text`) sont prêts pour la voix de CAR-3.
- **Les essais** : `car.rs` (l'origine, l'état qui s'éteint, la consigne, `ear_text` sur du code, un tableau, des chemins et des adresses, un texte long, sans `<spoken>`, une erreur ; les feux verts ; Bypass), `mcp/car_tests.rs` (l'origine gardée chez un agent et chez l'Overseer, l'appareil qui conduit, chaque refus du chef et d'un agent et la demande déposée, Auto qui reçoit sans être autorisé, Bypass qui ne reçoit rien, la liste et ses exclusions, `servers.carMode`), Vitest (`UserMessage.test.ts`).

### Escouade en voiture, la voix, CAR-3 (ESC-725, 2026-12-05)

La voix d'un appel de la voiture, menée par le cœur **sans fenêtre** (`docs/CAR.md` § 4 et 8.7, spec « Escouade en voiture ») : `src-tauri/src/car_voice.rs`, et le flux Opus dans `crates/escouade-voice-local/src/stream.rs`. La même chose sur le poste et dans `escouade-server` (le cœur sans fenêtre, `Headless`).

- **`car_voice_open`** (portée `phone`) : `{ agent: "<id>" }` ou `{ overseer: true }`, `channel: "__CHANNEL__:<n>"`, `codec: "opus"` (seul permis), `origin`, `resume?` ; la réponse `{ voice: "<id>" }`. **Un appel à la fois par appareil** (l'appareil de la connexion, jamais un argument) : un appel neuf du même téléphone raccroche le précédent (`closed`, `reason: "replaced"`) ; `resume` avec l'id de l'appel en cours le rattache au canal neuf (la reprise de CAR-2). Refusé : `servers.carMode` ou `voice.dictation` à `false` (`car_refusal`, CAR-1), un agent inconnu, archivé ou d'un projet privé, l'Overseer éteint.
- **Le son qui monte** : des trames binaires de sorte **6** (`Frame::Voice`), le canal sur 8 octets, un paquet Opus (48 kHz, mono, 8 Kio au plus). Le cœur le décode (`opus-pure`, du Rust seul : rien à construire dans l'image du serveur) **seulement quand l'appel écoute ou que l'agent travaille** (ESC-837 : une phrase dite pendant le tour part comme un message `car` de plus, accusée par un son bref descendu sur le canal) ; un paquet venu pendant qu'il parle et 600 ms après (l'écho de sa fin), ou sur le canal d'un appel fini, est jeté sans être lu.
- **Entendu** par la conversation vocale du cœur (`voice/conversation.rs`, la même que celle de la fenêtre), sa source nourrie par le flux (`stream::Fed`) au lieu du micro : la fin d'une phrase par le silence (le « Délai avant l'envoi »), puis Whisper ou le service en ligne de Réglages › Voix, avec la clé du cœur. **Envoyé** à l'agent comme un message `car` (`send_message_origin`, ou `overseer_send_from` pour l'Overseer) : la consigne de la voiture, les refus de CAR-1.
- **Dit** : à la fin du tour, le passage `<spoken>` du tour (gardé brut par l'agent né d'un message `car`, `AgentRt::car_spoken`) sous `ear_text()` ; une demande d'autorisation, `asking_text()` ; un tour que des phrases ajoutées prolongent, « Il continue avec ce que tu as ajouté. » après sa réponse, une fois. Lu par Piper ou la voix en ligne réglée, phrase par phrase, puis encodé en Opus 20 ms à la fois, en temps réel (120 ms d'avance), et envoyé sur le canal en trames de sorte 1 (`Channel`). Le silence ne part pas.
- **Les deux sons de l'attente** (ESC-986, `docs/CAR.md` § 8.7), sur le même flux Opus : un bref à la fin de chaque phrase, avant sa transcription (l'état est encore `listening`), puis un très discret toutes les 1,5 s jusqu'à la réponse (`listening` pendant la transcription, `thinking` ensuite). Un téléphone reconnaît la voix à l'état `speaking`.
- **Ce qui descend aussi**, sur le canal : `{ state: "thinking" }` pendant que la voix se prépare (le modèle de Whisper et la voix de Piper téléchargés la première fois, sur un serveur où aucune fenêtre ne l'a fait), puis `listening`, `thinking` (avec `text`, la phrase entendue, pour le natif seul), `speaking`, et `{ state: "closed", reason }` : `hungUp`, `replaced`, `idle`, `failed`.
- **Fermé** par `car_voice_close` (`{ channel?, origin }`), par un autre appel du même téléphone, ou par le cœur **après une minute sans parler ni tour en cours** (la minute ne court que pendant l'écoute).
- **« Arrêter »** (CAR-4, ESC-726) : `car_voice_interrupt` (`{ channel?, origin }`, portée `phone`, l'appel du téléphone seul) coupe la lecture en cours ; l'appel réécoute (`listening`, ou `thinking` en écoutant si le tour de l'agent n'est pas fini). Rien quand il ne parle pas. Le son qui monte pendant une lecture reste jeté : c'est le bouton qui interrompt, jamais la voix (l'écho d'une voiture tromperait l'interruption à la voix du poste).
- **Les stratégies** : `servers.carMode` et `voice.dictation` refusent l'appel ; `voice.onlineAllowed` à `false` le ramène à Whisper et Piper, quoi que disent les réglages.
- **La clé d'un service sur un serveur** : Réglages › Voix, sur un espace serveur et dans la page que sert `escouade-server --browser`, montre « La voix en voiture, sur Travail » (`CarVoiceOnServer.svelte`) : Whisper ou un service pour entendre, Piper ou une voix en ligne pour parler, et la clé du service gardée dans le fichier de secrets du serveur (« Gardée dans un fichier sur Travail »). Ses commandes sont **du poste** (portée `computer`) : `car_voice_get` (les choix, les services, **les services qui ont une clé**, jamais une clé), `car_voice_set`, `car_voice_key_set`, `car_voice_key_delete`. Un téléphone n'en voit ni n'en pose aucune.
- **Rien n'est gardé** (l'exception C10 à M9, `docs/MOBILE.md`) : ni le son (ni fichier, ni journal), ni le texte entendu ou dit dans le journal, qui ne dit que l'ouverture (l'appel, sa cible, le moteur) et la fin d'un appel (sa raison) ; une clé jamais.
- **Les essais** (nextest, `car_voice_tests.rs`) : le WAV de test envoyé comme le téléphone (Opus, 20 ms, en temps réel), entendu par le faux Whisper sur son modèle, le message `car` de l'agent, le passage dit par la fausse voix et rendu en Opus (décodé), rien sur le disque ni dans le journal ; un faux service en ligne (pour ElevenLabs) avec la clé du cœur, jamais sur le canal ni dans le journal ; `voice.onlineAllowed` ; les refus ; un appel par appareil, la reprise, le raccrocher, la minute de silence ; un tour long et l'Overseer ; **le même appel par le WebSocket de l'API distante d'un cœur sans fenêtre** (`Headless`, celui d'`escouade-server`). Dans `escouade-voice-local` : l'aller-retour Opus, le paquet trop grand, la source nourrie, la sortie en temps réel.

### Architecture retenue

Escouade embarque un pair WireGuard, et son serveur n'est jamais exposé à Internet : seul le port UDP de WireGuard l'est.

```
Téléphone (app WireGuard + app ou navigateur)
   │  UDP, chiffré par WireGuard
   ▼
Box  ── redirection du port UDP X ──▶  PC ou serveur : Escouade
                                         ├─ WireGuard en espace utilisateur (port X)
                                         ├─ pile réseau intégrée (adresse du tunnel, ex. 10.77.0.1)
                                         └─ API d'Escouade, joignable dans le tunnel seulement
```

- **WireGuard dans l'app, sans interface système.**
  - `boringtun` (ou `defguard_wireguard_rs`) pour le protocole, `smoltcp` pour une pile TCP/IP à l'intérieur d'Escouade.
  - Pas d'interface `wg0`, donc aucun droit administrateur :
    - pas de pilote Wintun sous Windows ;
    - pas de Network Extension sous macOS ;
    - pas de capacité réseau sous Linux.
  - Seul le trafic d'Escouade passe dans le tunnel.
- **Côté téléphone.** L'app WireGuard officielle (iOS, Android), configurée en scannant un QR code. Plus tard, peut-être, une app Escouade qui embarque WireGuard elle-même.
- **Pourquoi pas un port HTTP ouvert directement.**
  - Escouade lance des agents qui exécutent des commandes, ouvre des terminaux et écrit dans les dépôts. Un serveur HTTP exposé serait scanné en quelques minutes, et la moindre faille deviendrait une prise de contrôle de la machine.
  - Avec WireGuard, un paquet non signé par une clé connue est ignoré sans réponse. Un scan ne voit rien, et la surface exposée se réduit à une implémentation petite et très auditée.

### Configuration, pour l'utilisateur

1. Réglages › Téléphone › « Activer l'accès depuis le téléphone » : Escouade choisit un port UDP (modifiable), puis génère sa paire de clés et celle du téléphone.
2. Escouade dit quoi faire dans la box : rediriger le port UDP X vers l'adresse locale du PC, avec l'adresse et le port à recopier. Il essaie d'abord de l'ouvrir lui-même par UPnP ou NAT-PMP, et dit si ça a marché.
3. Escouade affiche un QR code qui contient la config WireGuard du téléphone :
   - sa clé privée ;
   - la clé publique d'Escouade ;
   - l'adresse publique et le port ;
   - `AllowedIPs` limité à l'adresse du tunnel ;
   - `PersistentKeepalive = 25`.
4. Sur le téléphone : app WireGuard › scanner le QR code › activer. L'interface d'Escouade s'ouvre à l'adresse du tunnel.

Plusieurs téléphones : un pair et un QR code par appareil, révocable un par un.

### Avec un serveur

Sur un VPS, les points durs du téléphone tombent :
- l'adresse publique est fixe ;
- il n'y a pas de CGNAT ;
- il n'y a pas de veille ;
- il n'y a aucun port de box à rediriger : le port UDP de WireGuard s'ouvre dans le pare-feu du VPS.

Le téléphone et le client de bureau visent alors la même machine, qui tourne H24.

### Points durs (sur le PC)

- **L'adresse publique.** Sans IP fixe, elle change. Pistes :
  - la relire régulièrement (un service « quelle est mon IP ») et prévenir quand le QR code est périmé ;
  - accepter un nom DynDNS saisi par l'utilisateur (DuckDNS, celui de la box).
- **CGNAT.**
  - Derrière une IPv4 partagée par l'opérateur, la redirection ne sert à rien.
  - Escouade doit le détecter : l'adresse de la box côté WAN n'est pas l'adresse publique vue de l'extérieur.
  - Il le dit, avec les issues : demander une IPv4 dédiée à l'opérateur, passer par IPv6, ou un relais (un VPS, justement).
- **IPv6.** Souvent disponible même derrière un CGNAT. Il faut alors ouvrir le port dans le pare-feu IPv6 de la box plutôt qu'une redirection.
- **Pare-feu du PC.** Windows demande l'autorisation au premier lancement ; macOS et Linux selon leur config.
- **Le PC en veille.** Rien ne répond. À dire dans l'interface ; une option peut empêcher la veille tant que l'accès est actif.
- **Authentification dans le tunnel.** Même dans le tunnel, l'interface demande un jeton d'appareil : c'est une défense en profondeur si une clé de téléphone fuit. Révoquer un téléphone retire son pair et son jeton.

### Ce que voit le téléphone

À décider :

- **Option A, l'interface web d'Escouade servie dans le tunnel.**
  - La même interface Svelte, sur l'API distante de la fondation, avec une mise en page mobile.
  - C'est le moins de code à écrire.
- **Option B, une app mobile dédiée.**
  - Plus agréable : notifications push, WireGuard intégré, pas d'app WireGuard à part.
  - Mais c'est une app iOS et Android à maintenir et à publier.

Proposition :
- A d'abord, centrée sur ce qui sert loin du PC :
  - la vue d'ensemble ;
  - les réponses aux autorisations et aux questions ;
  - l'envoi d'un message ;
  - le Kanban en lecture ;
  - l'ouverture du serveur de test d'un agent.
- Puis B si l'usage le justifie.

### Alternative sans WireGuard dans l'app

Si Tailscale (ou Netbird, Headscale) est installé sur la machine d'Escouade et sur le téléphone, Escouade peut simplement servir son interface sur l'adresse Tailscale de la machine. Il n'y a aucun port à ouvrir, et le perçage de NAT et les relais sont fournis, CGNAT compris. À proposer en plus de l'accès intégré, quand Escouade détecte Tailscale.

À ne pas faire : refaire Tailscale (perçage de NAT des deux côtés, relais hébergés).

## Ajouts du 2026-11-14 : l'app mobile et les agents sur le serveur

Demandé par l'utilisateur pour la 2.3, quand il a choisi la feuille de route du site :
- intégrer une vraie app mobile à cette étude ;
- voir comment les agents tournent côté serveur.

### Les agents sur le serveur, en auto-hébergé

C'est déjà le principe du mode serveur plus haut : les agents, leurs harness et leurs worktrees tournent sur la machine d'`escouade-server`. Le client de bureau et le téléphone n'en sont que des vues. En auto-hébergé, c'est gratuit : l'utilisateur fournit la machine.

À préciser dans les essais :
- **Les ressources** : la mémoire d'un agent et de son harness au repos et en tour, pour dimensionner un VPS (par exemple combien d'agents tiennent sur 4 Go). Le disque des worktrees.
- **La connexion des harness sur le serveur**, sans navigateur sur place : un code d'appareil, ou une adresse ouverte sur le poste. C'est déjà dans les tâches du mode serveur.
- **Avec le serveur d'équipe** (`docs/TODO-2.3.md`) : une machine en mode serveur est un appareil de l'équipe comme un autre. Elle détient les clés de l'équipe pour lire le Kanban, la spec et la mémoire de ses projets, et l'équipe peut la retirer comme on retire un membre.
- **Un réseau privé** (ESC-551, 2026-11-20) : des agents du serveur qui joignent un git, un registre ou une API derrière le VPN d'une entreprise ; l'étude est [`PRIVATE-NETWORK.md`](PRIVATE-NETWORK.md) (le serveur dans l'entreprise, ou `escouade-connector` et une sortie bornée à une liste d'hôtes), ses choix R1 à R12 restent à trancher.
- **L'isolement** : les agents d'un serveur partagé par plusieurs personnes tournent avec les droits du compte du service. Un utilisateur système par membre, ou un conteneur par projet, est à étudier avant d'ouvrir un serveur à plusieurs.

### L'app mobile

L'option B de « Ce que voit le téléphone » passe en tête. L'option A, l'interface web dans le tunnel, reste la première étape et le recours.

- **La technique, à choisir par une étude avec maquettes** (demande de l'utilisateur, qui a lu que Tauri 2 n'est pas au point sur mobile). Dans tous les cas, l'app est un client sur l'API distante de la fondation, sans cœur ni agent sur le téléphone. Les candidats :
  - **Tauri 2** : il reprend l'interface Svelte et le Rust sans pont. Mais ses plugins mobiles sont jeunes : le push passe par des plugins communautaires, avant leur 1.0. Le travail en arrière-plan et les outils de build sont moins mûrs. Il rend dans la WebView du système.
  - **Capacitor** : il reprend aussi l'interface Svelte, dans la même WebView. Ses plugins mobiles sont mûrs (push, biométrie, appareil photo pour le QR code). Le Rust passe par un plugin natif (Swift et Kotlin, par UniFFI).
  - **React Native** (avec Expo) : des vues natives, et un outillage mûr (notifications par Expo, builds et publication par EAS). Mais l'interface est à réécrire en React, et le Rust passe par un pont natif (UniFFI, par uniffi-bindgen-react-native).
  - **Flutter** : un rendu à lui, très régulier, et un pont Rust mûr (flutter_rust_bridge). Mais l'interface est à réécrire en Dart, un langage de plus pour l'équipe.
  - **L'étude est faite** (ESC-445, 2026-11-14) : `docs/MOBILE-STUDY.md`, avec les quatre maquettes de `mobile-study/` (branche `study/esc-445-ios`) et leurs mesures sous Android et iOS. Elle recommande **Capacitor** (l'interface Svelte reprise, le push et le QR code par des plugins officiels) et écarte Tauri 2 pour le téléphone ; la décision 5 reste à prendre.
- **Ce que l'étude mesure**, sur une même maquette (la liste des agents qui attendent, la réponse à une autorisation, une notification push qui réveille l'app fermée, le tunnel WireGuard en Rust) :
  - la fluidité d'une longue conversation (Markdown, blocs de code, diff) sur un Android d'entrée de gamme ;
  - le poids de l'app et le démarrage ;
  - le push sur les deux systèmes ;
  - le pont vers le Rust ;
  - la part de code reprise d'Escouade ;
  - l'effort de maintenance à deux systèmes.
- **Ce qu'elle vise** : le PC, un serveur auto-hébergé, ou plus tard une machine hébergée, choisis comme dans le client de bureau, une machine par vue.
- **WireGuard dans l'app.**
  - Le pair WireGuard d'Escouade (`boringtun` et `smoltcp`, en Rust) se compile pour iOS et Android : il n'y a plus besoin de l'app WireGuard à part.
  - L'appairage se fait par le même QR code.
  - Comme sur le PC, seul le trafic de l'app passe dans le tunnel. Il n'y a donc pas de VPN système, ni de Network Extension sous iOS.
- **Les notifications push**, quand l'app est fermée : un agent qui attend une réponse, un ticket en revue, une CI rouge.
  - APNs et FCM ne passent que par un serveur qui détient les identifiants de l'app : il faut un relais de notifications tenu par l'éditeur, même pour l'auto-hébergé.
  - Le contenu est chiffré de bout en bout : le relais ne voit qu'un réveil, et le téléphone déchiffre lui-même le texte de la notification.
  - Sans relais, c'est-à-dire si l'utilisateur le refuse, l'app ne sait rien tant qu'elle est fermée.
- **En arrière-plan** : iOS coupe vite les connexions d'une app en arrière-plan. Le push sert de réveil, et l'app se reconnecte quand on l'ouvre.
- **Sur l'appareil** :
  - les clés du pair et le jeton d'appareil sont dans le trousseau du système (Secure Enclave sous iOS, Keystore sous Android) ;
  - un verrou biométrique est possible avant de répondre à une autorisation ;
  - l'appareil est révocable depuis le PC ou le serveur.
- **Ce qu'on fait depuis le téléphone** : la vue d'ensemble, la conversation d'un agent, les réponses aux autorisations et aux questions (avec la commande entière affichée), l'envoi d'un message, le Kanban, la dictée, et l'aperçu du serveur de test d'un agent.
- **La publication** :
  - le compte développeur Apple existe déjà (signature macOS) ;
  - il faut un compte Google Play ;
  - la revue d'Apple s'applique à chaque version.

### Plusieurs serveurs pilotés par un seul Escouade

Demandé le 2026-11-14 : « avoir plusieurs serveurs Escouade pilotés par un seul Escouade (comme ça j'ai Escouade pour le taf, et en perso) ». Cela tranche dans un sens la décision 1 plus bas (une fenêtre par machine), et il faut l'étendre.

- **Des espaces, comme dans Slack.** Une colonne d'icônes à gauche, une par machine : le poste lui-même, le serveur du travail, le serveur perso.
  - Chaque icône porte le nombre d'agents qui attendent.
  - On passe de l'un à l'autre d'un clic ou par Ctrl+1, Ctrl+2.
  - Un espace peut aussi s'ouvrir dans sa propre fenêtre.
  - Le poste est un espace comme les autres, son cœur étant dans l'app.
- **Chaque espace est cloisonné** :
  - ses projets, ses agents, ses réglages, ses comptes, ses plugins et son serveur MCP sont les siens ;
  - rien ne passe de l'un à l'autre : ni un agent, ni une mémoire, ni un plugin, ni un secret ;
  - le client garde une connexion, un tunnel (SSH ou WireGuard) et un jeton d'appareil par serveur, rangés à part dans le trousseau.
- **Les notifications** arrivent de tous les espaces, avec le nom de l'espace en tête. Une vue « tout ce qui attend, partout » est possible, mais il faut décider ce qu'elle montre d'un espace de travail (voir plus bas).
- **Les règles d'une entreprise ne valent que pour son espace.** Celles du serveur d'équipe (`docs/TODO-2.3.md`) s'appliquent à l'espace du travail, jamais à l'espace perso. Mais un poste géré par l'entreprise (stratégies Intune, profil MDM) peut imposer des règles à toute l'app :
  - les serveurs permis, par exemple « seulement ceux de l'entreprise » ;
  - l'interdiction de la vue agrégée ;
  - ou que les notifications de l'espace du travail ne montrent pas leur contenu.

  C'est une attente classique d'un RSSI pour un poste de l'entreprise.
- **L'app mobile** a la même liste d'espaces, appairés un par un.
- **À étudier** :
  - ce que la barre des projets et la vue d'ensemble deviennent avec plusieurs espaces ;
  - le coût mémoire de plusieurs connexions ouvertes ;
  - la reprise d'un espace après une coupure, sans gêner les autres.
- **Le design côté client** (ESC-516, 2026-11-17) : [`SERVER-UX.md`](SERVER-UX.md) dessine « Se connecter à un serveur », ses états, la machine partout où elle compte et trois directions pour les espaces (l'aiguillage, les piles, la colonne), avec les choix S1 à S16 et les tickets MS-3 à MS-5.

**Décisions à prendre (en plus des quatre plus bas)** :
5. L'app mobile dès la 2.3, ou l'interface web d'abord ; et sa technique (Tauri 2, Capacitor, React Native ou Flutter), après l'étude.
6. Le relais de notifications push, offert à l'auto-hébergé ou non.
7. Plusieurs espaces dans un même Escouade (demandé) : la colonne d'espaces à la Slack, et ce qu'une vue agrégée peut montrer d'un espace de travail.

## L'ordre proposé

1. **Essais courts.**
   - Le cœur dans un process sans fenêtre, sous Linux sans affichage (VPS ou conteneur).
   - La connexion de chaque harness sans navigateur, sur un VPS.
   - `ssh -L` lancé par l'app, sous Windows, macOS et Linux.
   - `boringtun` et `smoltcp`, joints depuis l'app WireGuard d'un téléphone en 4G.
2. **La fondation, commune.**
   - Le contenu : `Host`, la macro des commandes, l'API WebSocket, le hub à plusieurs abonnés, l'état d'interface par client, les tampons des terminaux, le front sur deux transports.
   - Elle ne change rien de visible. On la teste en faisant tourner l'app de bureau sur l'API distante, en local.
3. **Le mode serveur.**
   - Côté serveur : `escouade-server`, le service systemd, l'appairage, les secrets en fichier, la mise à jour.
   - Côté client : « Se connecter à un serveur », et tout ce que dit la table « Ce qui change de machine ».
4. **Le téléphone.** L'interface web servie dans le tunnel (option A), vers le PC ou le serveur, avec WireGuard intégré.

**Taille.** Un chantier de l'ordre du redesign. Il passe après les plugins de la 2.1, qui touchent aussi le cœur et ses événements : le bus de faits de `PLUGINS.md` sert aussi aux notifications d'un client distant. La version reste à décider.

## Décisions à prendre

1. **Une fenêtre par machine**, locale ou serveur, avec la bascule dans la barre de titre ? Ou des projets de plusieurs machines mêlés dans la barre des projets ? Proposition : une machine par fenêtre d'abord.
2. **Le tunnel par défaut du mode serveur** : SSH (proposé), WireGuard intégré ou Tailscale.
3. **La version** : après les plugins (2.2 ?), avec le téléphone.
4. **La distribution du serveur** : un binaire et systemd (proposé), puis une image Docker ?
5. **Le client navigateur servi par `escouade-server`** (ESC-655, 2026-11-26) : étudié d'après le fork d'OshOEz dans [`BROWSER-CLIENT-STUDY.md`](BROWSER-CLIENT-STUDY.md), tickets BC-1 à BC-9 proposés ; ses quatre choix ont été tranchés par l'utilisateur, (a) pour chacun : le client fait, éteint par défaut et allumé par `--browser` (B1) ; l'appareil du navigateur tenu par une clé WebCrypto non extractible et un défi signé (B2) ; la socket Unix par défaut pour le service d'`install.sh`, le port pour l'image et le proxy (B3) ; le navigateur permis derrière un proxy, en HTTPS seulement (B4).

## Tâches

**Fondation**
- [x] Essai : le cœur sans fenêtre sous Linux sans affichage (ESC-451, `headless_tests.rs`).
- [ ] Essai : `ssh -L` lancé par l'app sur les trois systèmes.
- [x] Le cœur sans Tauri : le trait `Host` à la place de l'`AppHandle` ; un verrou par fichier à la place de `single-instance` hors bureau (ESC-451).
- [x] L'API distante : une seule liste des commandes (macro) pour l'IPC et la WebSocket ; les flux binaires des terminaux multiplexés ; la poignée de main des versions (ESC-478, `remoteapi`).
- [x] `hub.rs` à plusieurs abonnés ; `UiState` par client ; une réponse fermée chez les autres clients (ESC-478).
- [x] Un tampon de sortie pour chaque terminal et chaque lancement ; la reprise d'un client après une coupure (ESC-495, `termlog`, `remoteapi::sessions`).
- [x] `ipc.ts` sur deux transports ; l'app de bureau testée sur l'API distante en local (e2e) (ESC-495, `src/lib/transport.ts`, la part « remote API »).
- [x] La file d'envoi bornée, les bornes des connexions et des poignées de main ratées ; les corps bruts en trames binaires (ESC-495).

**Mode serveur**
- [ ] Essais : la connexion de Claude Code, Codex, Copilot CLI, Cursor CLI et OpenCode sur un VPS, le navigateur sur une autre machine.
- [x] `escouade-server` pour Linux x64 et arm64, sans WebKit ni GTK ; `escouade-server pair` et `devices` ; ses journaux ; l'arrêt propre à SIGTERM (ESC-514, `src-tauri/src/server`, le job « Server (Linux) »).
- [ ] Le service systemd et sa commande d'installation ; l'image Docker.
- [x] Les secrets dans un fichier lisible du seul propriétaire, sur un serveur ; le fait dit au client (`welcome.secretsInFile`) (ESC-514).
- [x] L'interface dit que les secrets d'un serveur sont en fichier (ESC-538, `SecretsOnServer.svelte`).
- [ ] La mise à jour du serveur (même signature que l'updater), proposée par le client à sa version.
- [x] Dans le client : « Se connecter à un serveur » (hôte SSH, appairage), la machine dans la barre de titre, le retour en local (ESC-537).
- [x] La table « Ce qui change de machine » (ESC-538) :
  - le navigateur des dossiers du serveur ;
  - l'envoi des logos et des fichiers joints ;
  - le téléchargement des fichiers des agents ;
  - les ports des serveurs de test relayés ;
  - les notifications rendues par le client ;
  - la voix sur le poste ;
  - la connexion d'un compte relayée ou par code, les secrets en fichier dits, « Afficher dans l'Explorateur » vers le panneau Fichiers.
- [x] Un e2e `escouade-server` + client par une redirection locale (ESC-514, `tests/e2e/server.spec.ts`).

**Téléphone**
- [ ] Essais : `boringtun` + `smoltcp` dans un binaire de test, joint depuis l'app WireGuard d'un téléphone en 4G, sous Windows, macOS et Linux.
- [x] Module `phone` (backend) (ESC-567, `src-tauri/src/phone`) :
  - le pair WireGuard et la pile réseau ;
  - l'API distante dans le tunnel ;
  - les pairs et la clé gardés (la clé privée du tunnel dans le trousseau, en fichier sur un serveur).
- [x] Ouverture du port par UPnP et NAT-PMP, détection du CGNAT et de l'adresse publique, suivi de son changement (ESC-567, `phone::nat`).
- [ ] Réglages › Téléphone :
  - [x] l'activation et le port (ESC-567) ;
  - [ ] un QR code par appareil (MO-4) ;
  - [ ] la liste des appareils et leur révocation (les téléphones du tunnel et « Retirer » : ESC-567 ; le pair retiré avec le jeton : MO-4) ;
  - [x] l'état : port ouvert ou non, adresse publique, dernière connexion (ESC-567).
- [ ] La mise en page mobile des écrans retenus (option A).
- [x] Détection de Tailscale et de son adresse (ESC-567, `phone::tailscale`).

**Docs**
- [ ] README et site : le mode serveur (installation sur un VPS, connexion par SSH) et l'accès depuis le téléphone.
- [ ] La FAQ « Où vont mes données ? » : elle doit mentionner ces deux accès, et les identifiants des comptes sur le serveur.
