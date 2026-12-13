---
title: "Plusieurs équipes, un compte"
subject: "serveur-equipe"
sources: ["docs/TEAM-MULTI.md §3, §8, §10.1, §17 (MT-1, MT-3, MT-8)","crates/escouade-team/src/account.rs","crates/escouade-team-server/src/pair.rs","crates/escouade-team-server/tests/accounts.rs"]
tickets: ["ESC-859","ESC-867"]
decisions: []
compared: null
---

# Plusieurs équipes, un compte

Sur un serveur d'équipe (protocole 2), un appareil a un compte, et ce compte est dans une ou plusieurs équipes du serveur (voir « Le client de l'équipe » et « Le serveur d'équipe »). Cette page dit comment un compte gagne ou perd un appareil : une fois pour toutes ses équipes.

## Les appareils du compte

- **Réglages › Serveurs › Serveurs d'équipe** liste les serveurs d'équipe de ce poste, chacun avec ses équipes ici. Deux gestes par serveur : « Ajouter un appareil à mon compte » et « Appareils du compte ».
- **Appareils du compte** lit `GET /v2/me` : les appareils non révoqués du compte. Celui de ce poste est marqué « cet appareil » et ne se retire pas d'ici ; les autres ont « Retirer ».

## Ajouter un appareil à son compte

- **Un seul code pour toutes les équipes.** L'appareil dans le compte ouvre un créneau du compte (`POST /v2/accounts/devices/pair`) et montre un code court de 10 caractères, comme pour une équipe : un créneau de 5 caractères, un secret de 5, **un seul essai**, **dix minutes**. Le relais ne porte que les messages de SPAKE2 et une réponse scellée.
- Le nouvel appareil tape, dans « Rejoindre mon compte par un code », l'adresse du serveur et le code. L'essai lui rend un jeton ; un mauvais code le dépense, et rien n'entre : il faut un nouveau code.
- **La réponse scellée** (clé de SPAKE2, XChaCha20-Poly1305) porte, pour chaque équipe du compte où l'appareil est administrateur ou membre, une invitation « ses propres appareils », le jeton d'entrée au compte, et **les empreintes épinglées des serveurs** de ce poste (voir plus bas). Le serveur n'en garde que l'empreinte SHA-256 du jeton, et les équipes qu'il ouvre.
- **Un octroi, à usage unique.** Avec le jeton, le nouvel appareil s'inscrit au compte (`POST /v2/accounts/devices`, sans session, sous la limite de débit de l'appairage) : il reçoit d'un coup les appartenances de l'appareil qui l'a fait entrer, avec le même rôle, dans chaque équipe nommée. Le jeton ne sert qu'une fois, et pas après dix minutes ; un appareil qui est une machine d'une équipe n'ouvre pas de créneau du compte.
- **Les six mots.** Le nouvel appareil envoie, dans chaque équipe, sa demande d'entrée MLS. L'appareil dans le compte les lit, puis montre six mots tirés de toutes ces demandes à la fois, et le nouvel appareil montre les siens. « Les mots sont les mêmes » le fait entrer dans chaque équipe par un commit « ses propres appareils » (SR2-08, une équipe après l'autre) ; « Les mots diffèrent » annule les invitations, et rien n'entre dans le groupe. Admettre se fait sur le bureau seulement.

## Les empreintes des serveurs, sans TOFU

- Le nouvel appareil joint le serveur avant d'y avoir une épingle : il ne parle d'abord qu'au certificat qu'il voit, et n'y envoie aucun secret (le code ne quitte pas le PAKE).
- La réponse scellée, authentifiée par le code, porte l'empreinte épinglée de ce serveur. Le nouvel appareil la compare au certificat vu **avant** d'envoyer le jeton : une autre empreinte, et il s'arrête. Le serveur est alors épinglé comme connu, jamais « vu une première fois ».
- Les empreintes des autres serveurs du poste qui donne arrivent aussi ; elles s'ajoutent à celles du nouvel appareil sans jamais en remplacer une.

## Retirer un appareil du compte

- « Retirer » un appareil du compte le **retire de toutes les équipes** : le serveur d'abord (`POST /v2/accounts/devices/{appareil}/revoke`) coupe ses appartenances, ses sessions et son direct, puis révoque l'appareil ; il est refusé partout, dans chaque équipe comme sur `/v2/me`. Ensuite, dans chaque équipe, un commit le retire du groupe et ouvre une nouvelle époque.
- On ne retire pas l'appareil de ce poste par ce geste (« Retirer le serveur » sert à cela). Un appareil qui est le dernier administrateur d'une équipe n'est pas retiré (`409 last_admin`) : on nomme d'abord un autre administrateur.
- Les routes du compte n'ouvrent rien d'un autre compte : un appareil d'un autre compte reçoit 404 sur le créneau ou l'appareil d'un autre. `tests/isolation.rs` en a une ligne par route.
