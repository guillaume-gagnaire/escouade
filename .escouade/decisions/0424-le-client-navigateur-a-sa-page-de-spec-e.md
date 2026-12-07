---
number: 424
id: "le-client-navigateur-a-sa-page-de-spec-e"
title: "Le client navigateur a sa page de spec et sa page du site, à part du mode serveur"
date: "2026-12-05"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-719"
pages: ["a-distance/client-navigateur","a-distance/mode-serveur","a-distance/api-distante","a-distance/ce-qui-change-de-machine","store/store-dans-l-app"]
tickets: ["ESC-719","ESC-655","ESC-704","ESC-711","ESC-714","ESC-715","ESC-706","ESC-707","ESC-717","ESC-720"]
documents: ["docs/BROWSER-CLIENT-STUDY.md","docs/REMOTE.md"]
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/client-navigateur","added":89,"removed":0},{"page":"a-distance/api-distante","added":5,"removed":5},{"page":"a-distance/ce-qui-change-de-machine","added":4,"removed":4},{"page":"a-distance/mode-serveur","added":9,"removed":35},{"page":"store/store-dans-l-app","added":1,"removed":1}]
accepted_at: "2026-12-07T08:31:29+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

BC-1 à BC-7 ont fait le client navigateur d'`escouade-server` et ont chacun tenu leur part de doc : la page servie et l'appareil du navigateur dans *Le mode serveur* (deux sections), les origines et la poignée de main dans *L'API distante*, le tableau dans *Ce qui change de machine*, les plugins dans *Le store dans l'app*. Le site n'en disait que des bribes (`install.sh --browser`, l'option `--browser`, la PWA du téléphone, la vue Plugins dans le navigateur) : rien de l'appairage d'un navigateur, de « Oublier ce serveur », du proxy HTTPS ni de ce qui manque dans la page. BC-8 (ESC-719) relit l'ensemble, le compare au code et le fait tenir.

## Décision

1) **Une page de spec « Escouade à distance › Le client navigateur »** réunit le client : l'allumer, y accéder (le tunnel vers la socket ou le port, un proxy HTTPS déclaré par `--allow-host`, jamais `http://`), la page servie (BC-1) et l'appareil du navigateur (BC-2), déplacés de *Le mode serveur* sans changer ce qu'ils disent ; puis un résumé de BC-3, BC-4, BC-7, BC-8 et BC-9 qui renvoie aux pages qui les détaillent. *Le mode serveur* n'en garde qu'un paragraphe ; *L'API distante* garde le protocole (les origines, le défi signé), *Ce qui change de machine* son tableau ligne par ligne. 2) **Une page du site « Le client navigateur »** (fr, en, `browser-client`), juste après « Mode serveur » dans « Démarrer », plutôt qu'une section de plus : « Mode serveur » décrit l'installation et l'accès d'un serveur et pèse déjà 47 Ko ; le client navigateur est un usage à lui, avec ses gestes (appairer un navigateur, l'oublier), son tableau « Dans l'app, dans le navigateur », ce qui manque et son dépannage. « Mode serveur », « Se connecter à un serveur » et « Installer un plugin » y renvoient. 3) **Derrière un proxy, la doc donne un exemple de Caddy filtré par adresse**, le service d'`install.sh` sur un port (`--port`) et le nom et le proxy déclarés par un fichier de `systemctl edit` (`ESCOUADE_SERVER_ALLOW_HOSTS`, `ESCOUADE_SERVER_TRUST_PROXIES`), qui survit à une nouvelle installation : `install.sh` n'a pas d'option pour eux. 4) **Les pages comparées au code** (le 2026-12-05) : *Le client navigateur*, *Le mode serveur*, *L'API distante*, *Ce qui change de machine* ; aucun écart trouvé hors des renvois et des « pas encore » périmés (l'e2e et la documentation sont faits).

## Conséquences

Une seule page dit où est quoi du client navigateur ; les « Pas encore » du client sont rangés là (le relais des ports, la voix, « Mettre à jour le serveur » depuis la page, les constats de BC-9). Les liens « voir *Le mode serveur*, « Le client navigateur » » des pages voisines mènent à la nouvelle page. Rien ne change dans le code. Une option `--allow-host` d'`install.sh` éviterait le fichier de `systemctl edit` : à proposer si le cas revient.
