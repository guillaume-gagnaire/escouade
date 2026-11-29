---
number: 389
id: "installer-un-harness-sur-la-machine-de-l"
title: "Installer un harness sur la machine de l'espace : la commande de son système, d'un poste, jamais en root, journalisé"
date: "2026-11-29"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-733"
pages: ["harness/comptes","a-distance/mode-serveur"]
tickets: ["ESC-733"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"harness/comptes","added":4,"removed":0},{"page":"a-distance/mode-serveur","added":4,"removed":0}]
accepted_at: "2026-11-29T02:29:41+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

Connecté depuis Windows à un `escouade-server` sous Docker, Réglages › Comptes et harness proposait `irm https://claude.ai/install.ps1 | iex` pour installer Claude Code sur un serveur Linux : la commande était choisie d'après le système du poste. La doc du site disait qu'Escouade installait les harness du serveur, mais rien ne les installait.

## Décision

1. L'accueil du serveur dit son système (`Machine.os` : `windows`, `mac`, `linux`). La fenêtre montre la commande de ce système ; un serveur d'avant, qui ne le dit pas, est pris pour un Linux (ce sur quoi `escouade-server` tourne).
2. « Installer » (`harness_install`) lance sur la machine du cœur la commande du manifeste du plugin, jamais un texte du client, par PowerShell sous Windows et `sh -c` ailleurs, dans le HOME du compte du cœur. Une confirmation montre d'abord la commande, la machine et le plugin (l'avertissement de SEC-30 pour un plugin tiers).
3. D'un poste seulement : portée `computer` dans `remoteapi/list.rs`, vérifiée aussi dans la commande. Un cœur qui tourne en root refuse d'installer.
4. Chaque départ, refus et fin est écrit dans `harness-installs.jsonl` des données du cœur (quand, l'appareil, la commande, le plugin, l'état, le code), en plus du journal de l'app.
5. La recherche du chemin regarde aussi `~/.npm-global/bin`, le préfixe de `NPM_CONFIG_PREFIX` et un préfixe `~/` de `~/.npmrc` sous le HOME du cœur.

## Conséquences

Un harness s'installe sur le serveur sans terminal. Le terminal du conteneur reste le repli. La sortie d'un run est gardée en mémoire jusqu'au redémarrage du cœur, et dans un fichier des données jusqu'au run suivant.
