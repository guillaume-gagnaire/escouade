---
number: 405
id: "cloisonnement-windows-wb-2-le-lanceur-ve"
title: "Cloisonnement Windows, WB-2 : le lanceur vérifie sa configuration au lieu de la croire, et SChannel reste hors de la barrière"
date: "2026-12-03"
state: "accepted"
origin: "ticket"
origin_ref: "ESC-708"
pages: ["projets/cloisonnement-windows"]
tickets: ["ESC-708"]
documents: []
supersedes: []
superseded_by: null
changes: [{"page":"projets/cloisonnement-windows","added":13,"removed":1}]
accepted_at: "2026-12-03T03:15:14+01:00"
accepted_by: "Guillaume Gagnaire"
---

## Contexte

WB-2 (ESC-708) construit `escouade-fence-run.exe` après le go de WB-1. Ce lanceur reçoit ses SID d'un fichier du dossier de données d'Escouade. Une liste fausse affaiblit la barrière : SYSTEM en plus ouvre les processus d'un autre ensemble par le DACL par défaut, et sans le SID de l'ensemble les ACE de refus ne valent plus. Un fichier qu'un agent peut écrire lui laisse choisir l'ensemble de son prochain lancement. L'essai réel de WB-1 a aussi montré que SChannel casse sous le jeton (`SEC_E_NO_CREDENTIALS`), et le ticket demandait d'en chercher la cause.

## Décision

- Le lanceur ne croit pas la liste du fichier : il la compare à la seule liste admise (l'utilisateur et la session de son propre jeton, les cinq groupes ordinaires, le SID `S-1-9-…` de l'ensemble). Toute autre liste est un refus.
- Avant le lancement, le lanceur vérifie, par de vraies ouvertures sous le jeton de la barrière, que ni le fichier ni ses dossiers ne se modifient, ne se déplacent ni ne changent de droits. Sinon, il refuse.
- Un lanceur déjà restreint ou en faible intégrité refuse de poser une barrière.
- Le jeton dérivé est relu avant le lancement. Chaque étape a son code de sortie (`0xE5CF0001` à `0xE5CF000C`) et sa ligne lisible, et rien n'est lancé après un refus.
- SChannel n'est pas réparé dans le jeton. La recherche (copie du lanceur d'essai, `curl.exe`) montre que LSA refuse SChannel à tout jeton restreint, même avec tous les groupes de l'utilisateur, SYSTEM dans la liste, ou un jeton « write-restricted ». Seule la faible intégrité sans liste restrictive passe, et elle n'est plus une barrière. WB-4 donne aux harness un TLS hors de SChannel.

## Conséquences

WB-4 écrit la configuration à chaque lancement (la session change à chaque ouverture de session Windows), dans un dossier jamais étiqueté « bas ». Il pose les variables d'OpenSSL et des racines (`http.sslBackend=openssl`, `SSL_CERT_FILE`, `CODEX_CA_CERTIFICATE`, `NODE_EXTRA_CA_CERTS`). Copilot CLI attend un relais réseau hors du jeton.
