---
number: 396
id: "la-pwa-du-telephone-vit-sur-l-origine-du"
title: "La PWA du téléphone vit sur l'origine du serveur, jamais sur un domaine d'Escouade, avec un seul service worker"
date: "2026-11-29"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-5"
pages: ["a-distance/mode-serveur","a-distance/api-distante","a-distance/app-mobile"]
tickets: ["ESC-5"]
documents: ["docs/REMOTE.md","docs/BROWSER-CLIENT-STUDY.md","docs/MOBILE.md"]
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/mode-serveur","added":13,"removed":1},{"page":"a-distance/api-distante","added":3,"removed":3},{"page":"a-distance/app-mobile","added":4,"removed":0}]
accepted_at: "2026-11-29T12:44:23+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

L'utilisateur veut l'app du téléphone sans store : une PWA à installer, qui s'ouvre hors ligne, avec les fonctions de l'app des stores. Le chef et l'utilisateur ont choisi qu'elle soit servie par le serveur de l'utilisateur. Deux contraintes viennent de BC-2 (ESC-711) : la clé de l'appareil est liée à l'origine de la page ; sa revue de sécurité refuse tout service worker sur l'origine (un service worker laissé par une autre page pourrait servir sa page et signer avec la clé à chaque ouverture).

## Décision

1) La PWA est servie par `escouade-server --browser` à `/m/` de l'origine du serveur (`https://<son domaine>` derrière un proxy TLS déclaré, ou `http://localhost:<port>` par le tunnel SSH), **jamais par un domaine d'Escouade** : un domaine commun ferait d'un seul site la clé de tous les serveurs. 2) Son appareil est la clé du navigateur de BC-2, gardée à part de celle de la page de `/`, avec **la portée d'un téléphone** (`scope: "phone"` à l'appairage, jamais plus que le code) ; aucun jeton dans la page. 3) **Un seul service worker sur l'origine, celui d'Escouade** : le serveur ne sert le script du binaire qu'à `/m/sw.js` exactement, avec `Service-Worker-Allowed: /m/` ; tout autre script demandé comme service worker reçoit celui qui se désinscrit ; les pages d'Escouade désinscrivent toute autre inscription au démarrage ; les pages de `/m/` ont un `worker-src` réduit au script d'Escouade et aux `assets/` de l'app. 4) Le service worker ne garde que la coquille et ne répond jamais pour `/`, l'API ou `/remote`. 5) Le verrou avant une réponse qui fait agir un agent est WebAuthn avec l'authentificateur du téléphone (`userVerification: "required"`), vérifié par la page ; sans lui, ces gestes sont refusés. 6) Restent à l'app des stores : les notifications (Web Push, un ticket à part), le tunnel WireGuard, la dictée de l'app (la PWA n'a que celle du clavier), le Keystore ou la Secure Enclave.

## Conséquences

L'app s'installe sans store sur tout serveur joignable en https, et sur le poste par le tunnel SSH (`localhost`, que WebAuthn accepte ; pas `127.0.0.1`). La revue de BC-2 tient : aucun service worker étranger ne survit sur l'origine, et celui d'Escouade ne peut servir que `/m/`. Le binaire grossit d'environ 1,9 Mo compressés. Le verrou WebAuthn garde le geste sur le téléphone, comme celui des stores ; il n'est pas une preuve pour le serveur. Une PWA sur `127.0.0.1` n'a pas de verrou et ne peut pas faire agir d'agent. Restent : Web Push (ticket ESC-L739), et l'essai sur de vrais téléphones Android et iPhone.
