---
number: 390
id: "escouade-server-sort-en-2-et-3-quand-le"
title: "escouade-server sort en 2 et 3 quand le relancer ne changerait rien, et install.sh le dit à systemd (RestartPreventExitStatus), allume le client navigateur et installe une archive locale signée"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-707"
pages: ["a-distance/mode-serveur"]
tickets: ["ESC-707","ESC-655","ESC-704"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/mode-serveur","added":19,"removed":6}]
accepted_at: "2026-11-29T07:52:48+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Les unités d'install.sh ont Restart=always : utile après une panne et après l'arrêt d'une mise à jour, mais un serveur qui ne peut pas démarrer (un autre tient déjà son dossier de données, une option fausse, --browser sur un programme sans sa page) sortait en 1 ou 2 comme une panne, et systemd le relançait toutes les 3 s jusqu'à sa limite de démarrage, le journal plein du même refus. L'étude du client navigateur (ESC-655, § 3, BC-6) proposait des codes à eux et RestartPreventExitStatus, install.sh --browser (décision 357 : éteint par défaut, allumé à l'installation) et install.sh --archive pour un serveur construit depuis les sources.

## Décision

1. Les codes de sortie d'escouade-server sont stables et dits par --help (« Codes de sortie ») et la page « Mode serveur » du site : 0 fait, 1 une panne, 2 des arguments ou une configuration invalides (une option inconnue ou mal formée, --browser sans la page, une socket refusée par son chemin ou ses dossiers), 3 ce qu'un autre serveur tient : le dossier de données, ou la socket de --socket (ESC-706). Le code se lit du type de l'erreur (headless::FolderHeld, server::Held, server::Invalid), jamais de son texte.
2. Les deux unités d'install.sh (de l'utilisateur et du système) gardent Restart=always et ajoutent RestartPreventExitStatus=2 3 : une panne, un plantage et l'arrêt d'une mise à jour sont toujours relancés, jamais un 2 ni un 3. install.sh dit aussitôt lequel a arrêté le service, au lieu d'attendre 120 s.
3. install.sh --browser écrit Environment=ESCOUADE_SERVER_BROWSER=1 dans l'unité (une ligne à part, l'ExecStart de la socket ou du port inchangé), --no-browser l'en retire ; sans l'un ni l'autre, rien ne l'écrit et un service qui l'avait le garde, en le disant. Allumé, la fin dit comment ouvrir la page : http://127.0.0.1:<port local>/ par le tunnel à la main qu'elle donne (vers la socket, ou le port avec --port), puis un code de pair.
4. install.sh --archive <fichier> installe une archive locale au lieu d'en télécharger une : sa SHA-256 (<fichier>.sha256) et sa signature (<fichier>.sig) à côté d'elle sont vérifiées comme celles d'un téléchargement, par la clé de l'updater ; sans elles, ou si l'une ne tient pas, elle est refusée. --insecure-unsigned (avec --archive seulement, pour un essai) passe la signature et le dit en grand sur les deux sorties.

## Conséquences

Un second serveur sur le même dossier ou la même socket, ou une unité mal réglée, s'arrête une fois, dit pourquoi dans journalctl et par install.sh, et attend qu'on corrige ; un vrai plantage reste relancé. Les refus de la socket d'ESC-706 sortaient en 1 et auraient été relancés en boucle : ils prennent 2 et 3, leurs messages inchangés. Les codes 2 et 3 sont un contrat : les changer demande de changer les unités déjà posées (relancer install.sh les réécrit). Un serveur construit depuis les sources s'installe par le même chemin vérifié qu'une release ; --insecure-unsigned laisse tourner un programme dont rien ne prouve l'origine, avec les comptes du serveur, d'où son avertissement. scripts/server-install-test.sh essaie tout sous un vrai systemd (NRestarts à 0 pour un jumeau sur le même dossier, sur la même socket, des arguments faux et une socket dans un dossier ouvert ; un SIGKILL relancé ; --browser par la socket et --no-browser ; --archive) ; un programme sans la page (la CI) y vérifie que --browser est refusé en 2 sans relance.
