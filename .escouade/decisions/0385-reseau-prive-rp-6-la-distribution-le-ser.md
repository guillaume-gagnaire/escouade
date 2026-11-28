---
number: 385
id: "reseau-prive-rp-6-la-distribution-le-ser"
title: "Réseau privé, RP-6 : la distribution, le service et la mise à jour du connecteur"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-602"
pages: ["a-distance/atteindre-un-reseau-prive"]
tickets: ["ESC-602"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/atteindre-un-reseau-prive","added":65,"removed":18}]
accepted_at: "2026-11-28T21:12:50+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

RP-6 (ESC-602) livre escouade-connector avec la release (§ 4.6, § 4.7 de docs/PRIVATE-NETWORK.md, R9 et R10). Plusieurs points n'étaient pas tranchés par l'étude : comment un service durci (ProtectSystem=strict, DynamicUser) se met à jour sans pouvoir écrire son programme ; comment le service Windows sous LocalService ouvre une clé scellée par DPAPI pour l'administrateur qui a lancé pair ; ce que contient la release et sous quel nom ; ce que fait une mise à jour qui « ne prend pas ».

## Décision

1. Les fichiers de la release : escouade-connector-<v>-linux-<x64|arm64>.tar.gz (statique musl ; le programme, la licence, connector.example.toml, l'unité systemd), escouade-connector-<v>-windows-x64.exe (signé par Artifact Signing), escouade-connector-<v>-macos-<arch>.tar.gz (sans service ni signature d'Apple), chacun avec sa SHA-256 et sa signature .sig par la clé de l'updater (le commentaire de confiance nomme le fichier) ; escouade-connector.json (sa version, le latest.json du connecteur) et install-connector.sh. L'image ghcr.io/…/escouade-connector est faite FROM scratch (le programme statique seul, 65532:65532), poussée par empreinte puis étiquetée et attestée une fois la release publiée, comme celles des serveurs.
2. La mise à jour à la main : escouade-connector update [--to X.Y.Z] [--check], jamais vers une version plus ancienne (pas de --downgrade : l'ancien est en .old), l'ancien gardé en escouade-connector.old, le service relancé (systemctl restart, ou le gestionnaire de services de Windows). Dans l'image, refusée : une nouvelle image est la mise à jour.
3. La mise à jour automatique (auto_update = true) : le service lit escouade-connector.json 10 minutes après son démarrage puis une fois par jour, par le proxy de connector.toml ; une version plus récente est téléchargée, sa signature vérifiée, puis posée dans son dossier d'état (update/) ; le service s'arrête dès qu'aucun flux n'est ouvert (code 75). Sous systemd, ExecStartPre=+escouade-connector apply-update (root, hors du bac à sable) vérifie de nouveau la signature et la version, et pose le programme ; sous Windows, le service le pose lui-même au démarrage suivant (son dossier de programme est modifiable par LocalService), relancé par les actions d'échec du service. Une version qui ne prend pas (le programme redémarré dit une autre version) est dite au journal et jamais retentée d'elle-même.
4. Linux : install-connector.sh (root) pose le programme dans /usr/local/bin, l'unité dans /etc/systemd/system (DynamicUser, StateDirectory 0700, ProtectSystem=strict, ProtectHome, NoNewPrivileges, RestrictAddressFamilies=AF_INET AF_INET6, CapabilityBoundingSet vide, filtre d'appels système, etc.) et connector.toml d'exemple, sans rien activer ni lancer avant l'appairage ; un mot de passe de proxy va dans /etc/escouade-connector/proxy.env (0600, lu par systemd). pair lancé par root dans le dossier du service donne ses fichiers au propriétaire du dossier.
5. Windows : escouade-connector install / uninstall [--purge] ; le service escouade-connector sous NT AUTHORITY\LocalService, démarrage automatique, non démarré par install ; son journal dans l'Observateur d'événements (source escouade-connector) ; %ProgramData%\escouade-connector réservé à SYSTEM, aux administrateurs et à LocalService (par SID) ; la clé privée scellée par DPAPI pour la machine (CRYPTPROTECT_LOCAL_MACHINE) au lieu du compte, pour que le service ouvre ce que pair, lancé par un administrateur, a scellé.

## Conséquences

Le connecteur ne parle à rien d'autre que son serveur, son proxy, les hôtes de son plafond et, seulement si on le lui demande, les releases. Le service Linux garde son bac à sable entier : la seule écriture du programme se fait par root, après une seconde vérification de signature. Le coût sous Windows : LocalService peut écrire le dossier de son programme (un connecteur détourné pourrait s'y installer à demeure) ; la mise à jour automatique y reste facultative, et un .msi pour Intune ou une GPO viendra plus tard si un service informatique le demande. Une clé scellée par DPAPI pour la machine s'ouvre par tout compte de la machine : seuls les droits du dossier la gardent. L'essai du service Windows ne tourne que dans la CI (un administrateur) ; celui de systemd tourne dans un conteneur dont systemd est le PID 1.
