---
number: 393
id: "le-client-navigateur-se-connecte-appaira"
title: "Le client navigateur se connecte : appairage par clé publique, poignée de main par défi signé, façade poste qui refuse et dit"
date: "2026-11-28"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-711"
pages: ["a-distance/api-distante","a-distance/mode-serveur"]
tickets: ["ESC-711"]
documents: ["docs/BROWSER-CLIENT-STUDY.md"]
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/api-distante","added":17,"removed":4},{"page":"a-distance/mode-serveur","added":21,"removed":6}]
accepted_at: "2026-11-29T10:08:44+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

BC-2 (ESC-711) met en œuvre la décision 356 (B2) : dans le navigateur, l'appareil est une clé WebCrypto non extractible, jamais un jeton. Il fallait fixer la forme du protocole (comment la clé s'appaire, comment le défi est fait, lié et vérifié, comment un appareil à clé oublie le serveur), ce que deviennent les appareils à jeton, et comment la page servie remplace ce que la fenêtre fait par Tauri sans faire semblant (étude ESC-655, § 1 : la façade `poste`).

## Décision

1) Appairage : `{"t":"pair"}` porte en plus `publicKey` (SPKI de P-256) et `browser` ; pris de la page servie seule (son `Origin`, `--browser` allumé, sur la boucle locale), jamais avec la clé d'un téléphone ; le serveur garde la clé publique, le navigateur et l'origine dans `remote-devices.json` (portée poste), ne fait ni ne rend aucun jeton. 2) Connexion : `{"t":"prove"}` à la place du `hello`, d'une connexion qui vient de l'origine même de l'appairage (toute autre origine acceptée pour la page, un nom d'`--allow-host` ou `localhost` pour `127.0.0.1`, n'a aucun défi) ; le serveur envoie un défi de 32 octets propre à la connexion, valable 10 s et une fois ; la page signe (ECDSA P-256/SHA-256, r||s) `escouade-browser-proof/v1`, le but, le défi, l'origine, l'appareil et la version ; le serveur compare le défi en temps constant, refait le texte avec l'`Origin` qu'il a lue et vérifie par `ring`. Chaque refus est un refus `token` compté comme une poignée de main ratée de la source ; un défi sans réponse à temps est refusé à part (`challenge`), compté aussi, et la page garde sa clé et réessaie. 3) Les appareils à jeton ne changent pas ; un appareil à clé n'est jamais trouvé par un jeton, et la trace d'un appareil à clé révoqué est hachée dans un domaine à elle (`escouade-browser-device:`), qu'aucun jeton présenté n'atteint. 4) « Oublier ce serveur » : `prove` avec `forget`, signé pour ce but, puis révocation par lui-même ; la page ferme sa connexion d'abord et efface sa clé même sans réponse. 5) La page : la marque de BC-1 la met sur RemoteTransport ; le refus `token` efface la clé et ramène l'appairage avec la trace ; le refus `version` recharge une fois par version du serveur. 6) Aucun Service Worker : le serveur répond à toute requête `Service-Worker: script` par un script qui se désinscrit, la page désinscrit au démarrage ceux de son origine, et la page d'appairage, la spec et la documentation disent de garder ce port à Escouade seul. 7) La façade `poste` (fenêtre, navigateur, tests) porte tout ce que l'interface demande à sa machine hors du cœur ; seuls `transport.ts` et `poste/window.ts` importent `@tauri-apps/*` ; dans le navigateur, ce qui n'est pas encore fait est refusé par une erreur nommée et dit en toast, jamais un `null`.

## Conséquences

Aucune donnée lisible par la page ne vaut un accès au serveur : une fuite (une page de la même origine, une extension, un XSS) ne dure que le temps de la page, sans Service Worker pour la rendre durable, et ne vaut que pour l'origine où l'appareil a été appairé. Le protocole gagne trois messages (`prove`, `challenge`, `proof`), deux champs de `pair` et le code `challenge`, sans rien retirer. `ring` devient une dépendance directe du cœur (déjà là par rustls). La fenêtre de bureau ne change pas de comportement : ses quatorze modules liés à Tauri passent par la façade. Revue de sécurité de BC-2 (2026-11-28) : la liaison à l'origine de l'appairage, les Service Workers, le domaine de la trace et le défi en retard sont venus d'elle. Restent à faire : ce qui change de machine dans le navigateur (BC-3), les plugins (BC-4), l'e2e (BC-7), « Mettre à jour le serveur » depuis la page.
