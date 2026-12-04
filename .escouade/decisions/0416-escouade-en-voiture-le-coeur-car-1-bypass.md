---
number: 416
id: "escouade-en-voiture-le-coeur-car-1-bypass"
title: "Escouade en voiture, le cœur (CAR-1) : Bypass seul retient le message de la voiture ; un agent en Auto le reçoit, ses autorisations ne se répondent jamais depuis la voiture"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-723"
pages: ["a-distance/en-voiture"]
tickets: ["ESC-723"]
documents: ["docs/CAR.md","docs/REMOTE.md"]
supersedes: []
superseded_by: null
changes: [{"page":"a-distance/en-voiture","added":6,"removed":4}]
accepted_at: "2026-12-04T02:16:52+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

`docs/CAR.md` § 7.1 disait qu'un message de la voiture ne part pas à « un agent qui agit sans demander (le mode Bypass, ou un mode qui accepte seul) ». Or « Auto » (un classifieur approuve ce qu'il juge sûr et demande le reste) est le mode par défaut des agents : le compter parmi « ceux qui acceptent seuls » aurait retenu presque tout message de la voiture. La question a été posée sur ESC-723 ; le chef (l'Overseer) a répondu pour l'utilisateur le 2026-12-03 : « Bypass seul », à une condition qui garde la règle « aucun feu vert depuis la voiture ». CAR-1 a aussi fixé ce que veut dire « une session de voiture » pour le cœur, et la stratégie `servers.carMode`.

## Décision

1. **Bypass seul retient le message de la voiture** (et un harness tenu pour Bypass, qui ne déclare aucun mode) : il ne part pas, il attend dans « À toi » (une demande « à répondre » qui le cite et le propose en réponse), et la voiture entend « il agit sans te demander : je te le garde pour le téléphone ».
2. **Un agent en Auto reçoit le message**, mais **chaque demande d'autorisation qu'il pose ensuite ne se répond jamais depuis la voiture** : elle reste dans « Attend ta réponse » et dans « À toi », pour l'ordinateur ou le téléphone hors de la voiture, et la voix le dit (« il te demande quelque chose, tu répondras à l'arrêt »).
3. **« Une session de voiture » est double**, et chacune refuse tout feu vert : le tour d'un agent (ou de l'Overseer) né d'un message `car`, jusqu'au prochain message de l'utilisateur qui n'en vient pas, transmis à l'agent à qui ce tour écrit ; et un téléphone qui a dit conduire (`device_car_state`, oublié seul après 15 minutes sans nouvelle), dont tout message compte comme venu de la voiture. Ce que le tour voulait faire est déposé dans « À toi » comme un « oui ou non » ; un « oui » donné à l'arrêt le lui rend.
4. **`servers.carMode`**, stratégie nouvelle, vraie par défaut et fausse sous `servers.contentlessNotifications`, refuse la liste et l'appel de la voiture sur un espace ; `voice.dictation` coupée refuse l'appel, pas la liste.
5. **La liste** montre l'Overseer au repos comme « prêt » (un état de plus que « t'attend » et « travaille »), et n'a que des nombres sous `servers.aggregateView` à `false`.

## Conséquences

- La page « Escouade en voiture » et `docs/CAR.md` § 7.1 disent la règle telle quelle ; `docs/REMOTE.md` décrit la part du cœur (« Escouade en voiture, le cœur, CAR-1 »).
- La voix (CAR-3) dit `ear_text()` d'un tour et la phrase d'un agent qui demande ; le natif (CAR-4, CAR-5) pose `origin: car` et dit `device_car_state`.
- À revoir par l'utilisateur : si « Auto » doit aussi retenir le message, c'est une ligne (`car::acts_alone`) et deux tests.
