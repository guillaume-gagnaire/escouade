---
number: 407
id: "vue-plugins-dans-le-navigateur-dossier-d"
title: "La vue Plugins dans le navigateur : « Depuis un dossier » par un dossier du serveur, le mode développement refusé, escouade:// absent, les liens en noopener,noreferrer"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-715"
pages: ["store/store-dans-l-app","a-distance/mode-serveur"]
tickets: ["ESC-715"]
documents: ["docs/BROWSER-CLIENT-STUDY.md"]
supersedes: []
superseded_by: null
changes: [{"page":"store/store-dans-l-app","added":9,"removed":0},{"page":"a-distance/mode-serveur","added":1,"removed":1}]
accepted_at: "2026-12-03T10:55:10+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

BC-4 (ESC-715, étude ESC-655 § 7) met la vue Plugins dans la page que sert `escouade-server --browser`. Ses commandes sont toutes servies à un poste, sauf `deep_links_take` (du bureau). Trois gestes supposaient la machine de la fenêtre : « Depuis un dossier… » et « Charger un dossier… » ouvraient le dialogue du système, et les liens `escouade://plugin/<id>` du site arrivent par le système. Les liens des pages d'un plugin passaient par l'ouvreur de Tauri, que la page n'a pas.

## Décision

1) « Depuis un dossier… », là où le cœur est ailleurs (la page servie, ou la fenêtre sur un serveur), ouvre la fenêtre d'installation sur un dossier du serveur (`fs_browse`, le composant de « Nouveau projet »), ou un chemin tapé, puis `plugin_inspect_folder` sur ce chemin ; jamais le dialogue. 2) « Charger un dossier… » (`plugin_inspect_dev`) y est refusé et dit en toast, sans rien demander au cœur : le mode développement suit un dossier qu'on écrit sur son poste. Le refus est de l'interface ; le serveur sert toujours `plugin_inspect_dev` à une fenêtre de bureau. 3) La page ne demande jamais les liens `escouade://` ; la page d'un plugin du store a « Copier l'identifiant » et dit d'installer depuis la vue Plugins du serveur. 4) La façade `poste` du navigateur ouvre un lien `http`/`https` seul, dans un nouvel onglet, avec `noopener,noreferrer` ; tout autre schéma est refusé par une `PosteRefusal` nommée (`opener`) et dit.

## Conséquences

Le store et ses vérifications (empreintes, sceau, révocation) restent au cœur du serveur : la page n'en refait aucune. Un plugin se met au point sur un poste, puis s'installe sur le serveur par un dépôt git, le store ou un dossier copié sur le serveur. La règle des liens (point 4) est celle que BC-3 (ESC-714) étend au reste de la page ; si BC-3 la pose ailleurs, les deux se réunissent à la fusion. Le refus du mode développement pourrait aussi se faire au serveur (une portée `desk` pour `plugin_inspect_dev` d'un navigateur) : laissé, faute d'un moyen pour le serveur de distinguer la fenêtre de bureau de la page à cette commande sans changer les portées.
