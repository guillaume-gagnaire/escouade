---
title: "Plusieurs équipes sur un serveur"
subject: "serveur-equipe"
sources: ["docs/TEAM-MULTI.md §3, §6.3, §7.1, §7.3, §9, §10.1, §17 (MT-1, MT-3, MT-5, MT-8)","crates/escouade-team-crypto/src/teamcode.rs, crates/escouade-team-crypto/vectors/team-code-v1.json","crates/escouade-team/src/teamcode.rs","crates/escouade-team-server/src/api.rs (les routes du code)","src-tauri/src/teams_code.rs, src/components/team/TeamCode.svelte","crates/escouade-team/src/account.rs","crates/escouade-team-server/src/pair.rs","crates/escouade-team-server/tests/accounts.rs","src-tauri/src/teams_account.rs, src/components/settings/TeamAccountDevices.svelte"]
tickets: ["ESC-859","ESC-864","ESC-867"]
decisions: []
compared: null
---

# Plusieurs équipes sur un serveur

Un serveur d'équipe (protocole 2) porte plusieurs équipes. Un appareil y a un compte, dans une ou plusieurs de ses équipes ; chaque route d'une équipe (`/v2/teams/{team}/…`) répond 404 à qui n'en est pas, la même réponse qu'une équipe qui n'existe pas (voir « Le serveur d'équipe »). Une équipe se trouve sur son serveur par **son code** ; une invitation par lien reste possible (voir « Entrer dans une équipe »).

## Le code d'équipe (MT-5)

- **Seize caractères** en base32 de Crockford (`K7Q4-M2XZ-8PRT-W9HB`) : 80 bits tirés par l'appareil d'un administrateur. La casse, les tirets et les espaces ne comptent pas ; `O` se lit `0`, `I` et `L` se lisent `1`.
- **Trois clés** en sont tirées par HKDF-SHA-256, chacune sous son libellé : `escouade/team-code/lookup` (l'**empreinte de recherche**, 16 octets), `escouade/team-code/card` (la clé de la carte), `escouade/team-code/request-mac` (la clé qui lie une demande au code, MT-6). Les vecteurs figés sont dans `crates/escouade-team-crypto/vectors/team-code-v1.json` (un code fictif).
- **Le serveur ne voit que l'empreinte de recherche** : jamais le code, ni la clé de la carte, ni celle des demandes. Un test lit chaque requête de chaque appareil (l'administrateur, un membre, un nouveau venu) à travers chaque geste, et le disque du serveur.
- **Le code est gardé dans le flux chiffré de l'équipe** (`escouade/arrival`), avec sa **génération** (1, 2, 3… : « Nouveau code » la monte) et les codes remplacés ou désactivés des sept derniers jours (la vie d'une demande), pour vérifier les demandes faites avec eux. Ce « carnet » est scellé à la **clé des demandes** : un membre ne le lit pas, ni le serveur.
- **La clé des demandes** (une paire HPKE par époque, comme la clé des coûts) est enveloppée pour les seuls appareils des administrateurs. Quand quelqu'un cesse d'être administrateur, l'appareil d'un administrateur en tire une nouvelle et y scelle à nouveau le carnet : l'ancien administrateur ne lit pas le code posé après. Il connaît encore celui de son temps : « Nouveau code » le retire.
- Seul un administrateur écrit dans `escouade/arrival` : le serveur refuse tout autre (403), et chaque appareil refuse à la lecture une entrée qu'aucun administrateur de son époque n'a signée.

## La carte

- Ce qu'un nouveau venu lit avec le code, et rien d'autre : le nom de l'équipe, son identifiant de groupe et ses six mots, ses administrateurs (membre et nom), la clé publique des demandes et son époque, la génération du code, le rôle d'arrivée, l'expiration, « Vérifier chaque arrivée », **l'empreinte du certificat du serveur** (la clé épinglée, absente pour un serveur à certificat public) et sa date.
- **Signée** par la feuille de l'appareil de l'administrateur qui l'a faite, puis **scellée** sous la clé de la carte (XChaCha20-Poly1305, l'identifiant de l'équipe en données associées), 8 Kio au plus.
- Posée sur le serveur sous l'empreinte de recherche seule (`PUT /v2/teams/{team}/code`, un administrateur), retirée par « Désactiver » (`DELETE`). L'appareil d'un administrateur la refait et la repose à chaque lecture de l'équipe où ce qu'elle dit a changé (le code, son rôle ou son expiration, le réglage, les administrateurs, la clé des demandes, le certificat).
- Lue par `GET /v2/codes/{lookup}` (avec une session, au rythme de l'appairage : une toutes les 5 s par adresse, rafale de 10). Un code inconnu, remplacé, désactivé, expiré ou malformé reçoit la même réponse : 404.
- **Refusée** chez le nouveau venu si elle ne s'ouvre pas sous son code, si le serveur l'a changée, la sert pour une autre équipe, ou sert sous cette empreinte la carte d'une autre équipe : « Ce code ne correspond à aucune équipe de ce serveur ».
- Le journal d'audit du serveur dit `code.set` (posé ou remplacé, avec le rôle et l'expiration) et `code.removed`, jamais le code ni son empreinte.

## Dans l'app

- **Membres › « Code d'équipe »**, aux administrateurs : le code en quatre groupes et sa génération, son expiration et le rôle d'arrivée ; « Copier l'invitation » (« Rejoins Acme dans Escouade : team.acme.fr, code K7Q4-M2XZ-8PRT-W9HB » et le lien) et « Copier le lien » ; « Nouveau code » (l'ancien ne trouve plus l'équipe, gardé sept jours pour ses demandes), « Désactiver » (après confirmation), « Expire » (Jamais, 24 h, 7 jours, 30 jours ; un code expiré reste affiché, « Expiré »), « Arrivée comme » (Membre par défaut, ou Administrateur). Sous le code : « Le code ne fait entrer personne. Chaque demande, liée à ce code, attend qu'un administrateur la fasse entrer. » Sans code : « Créer un code ». Sur l'appareil d'un administrateur qui n'a pas encore la clé des demandes, le panneau dit d'attendre un autre administrateur en ligne.
- **Réglages › « Vérifier chaque arrivée »**, coupé d'office : un interrupteur pour l'administrateur (« Le nouveau venu t'envoie six mots, que tu retrouves parmi trois suites avant de le faire entrer. »), lu par les membres. Il vit dans le flux chiffré de l'équipe, signé, et sur la carte : le serveur ne peut ni le couper ni le forger.
- **Le lien** `escouade://team/code/<serveur>/<code>` s'ouvre dans l'app, sur « Rejoindre une équipe » avec le lien rempli. Le journal de l'app n'en garde que le serveur ; un lien illisible est dit sans son code. La demande d'entrée par le code (le compte du nouveau venu, la demande liée au code, l'admission) vient avec MT-6 : d'ici là, la fenêtre reconnaît le code et dit de demander une invitation.
- Ces gestes sont ceux du bureau seul (`desk`), refusés à distance.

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
