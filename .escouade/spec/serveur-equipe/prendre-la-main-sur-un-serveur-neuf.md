---
title: "Prendre la main sur un serveur neuf"
subject: "serveur-equipe"
sources: ["docs/TEAM-MULTI.md §4.3, §4.4, §4.5, §5, §10.2, §17 (usages 5 à 8)","crates/escouade-cert (le certificat propre, les preuves, la rotation, le vérificateur du client)","crates/escouade-team-server/README.md (https : le certificat propre du serveur)","deploy/README.md (https: the server's own certificate)"]
tickets: ["ESC-857","ESC-872"]
decisions: []
compared: null
---

# Prendre la main sur un serveur neuf

Devenir propriétaire d'un serveur qu'on vient de lancer, depuis Escouade seul, sans qu'un inconnu le prenne avant soi, et sans console. Vaut pour les deux sortes : le serveur d'équipe (`escouade-team-server`) et le serveur d'exécution (`escouade-server`). Le mécanisme retenu (la clé du propriétaire inscrite d'avance, `ESCOUADE_OWNER`, posée par Escouade quand il déploie, et le code de prise du journal en repli) est décrit dans `docs/TEAM-MULTI.md` §5 et viendra avec MT-2 (équipe) et EX-2 (exécution). **Ce qui est construit (EX-0, ESC-872)** : https obligatoire, et la confiance dans le certificat du serveur, que la prise lie.

## https obligatoire

- Escouade ne joint un serveur qu'en `https://` (`wss://`). `http://` n'est permis que vers `localhost`, `127.0.0.1` et `::1`. Ailleurs, refusé avant toute requête : « Escouade ne se connecte qu’en https. Donne l’adresse en https:// du serveur. »
- **Chaque serveur choisit au démarrage**, et le dit au journal :
  - sur la boucle locale (et, pour le serveur d'exécution, sur sa socket Unix) : http, pour cette machine seule ;
  - **en mode proxy** (`--behind-proxy`, `ESCOUADE_TEAM_BEHIND_PROXY=1` / `ESCOUADE_SERVER_BEHIND_PROXY=1` ; impliqué par `--trust-proxy`, et par `--allow-host` pour le serveur d'exécution) : http pour le proxy qui tient TLS (Caddy, Traefik de Coolify, le tunnel SSH) ; `/.well-known/escouade` dit `"tls": "public"` ;
  - avec un certificat donné (`--tls-cert`, `--tls-key`, PEM) : ce certificat ;
  - sinon, **son propre certificat**.
- Les exemples Docker et Coolify des deux serveurs sont en mode proxy.

## Le certificat propre du serveur

- Tiré au premier démarrage par rcgen dans le dossier des données, sous `tls/` (`/data/tls` pour le serveur d'équipe, `/data/.escouade/tls` pour celui d'exécution, dans leurs images) : **ECDSA P-256, auto-signé, valable 20 ans**, au nom de la marque et de l'id du serveur (`escouade-team-server <id>`, `escouade-server <id>`, l'id tiré avec lui).
- **Ses noms** : ceux de `ESCOUADE_TLS_NAMES` (noms et adresses, séparés par des virgules ou des espaces), sinon le nom de la machine, `localhost`, `127.0.0.1`, `::1` et ses adresses sortantes. Des noms changés refont le certificat avec la même clé : son empreinte ne change pas.
- **Son empreinte** : le SHA-256 de sa clé publique (SPKI), montrée en base32 par groupes de 4 ; sa forme courte (80 bits, 16 caractères) entre dans le code de prise. Le journal l'écrit à chaque démarrage.
- **Sa clé privée ne sort jamais** : `tls/key.pem` (0600), aucune route ni commande de l'API ne la rend, et la sauvegarde du serveur d'exécution la laisse de côté (celle du serveur d'équipe porte sur la base et les fichiers, pas sur `tls/`). Un serveur restauré sans elle en tire une neuve : ses appareils l'ajoutent de nouveau.
- **Un certificat donné le remplace** : au démarrage qui le prend, le serveur signe par sa propre clé le passage vers lui (la même déclaration qu'une rotation), puis l'efface ; les appareils qui l'avaient épinglé le suivent, sur la validation publique désormais.
- `/.well-known/escouade` dit `tls` (`own` ou `public`) et la chaîne des rotations signées (`rotations`) ; jamais une clé.

## La confiance du client

- **Ce qu'il valide** : d'abord la validation publique (les autorités du système et de Réglages › Avancé › Réseau, l'inspection du proxy comprise) : **certificat public**. Sinon, un certificat auto-signé à la marque d'Escouade, dont la signature tient : **certificat propre**, à épingler. Sinon : **refusé**, « Le certificat de {hôte} n’est pas valable : Escouade ne s’y connecte pas. »
- **Les épingles** : par `hôte:port`, le SHA-256 de la clé, l'id et la sorte du serveur, dans `server-pins.json` du dossier des données. Un serveur épinglé n'est plus validé que par son empreinte.
- **Rien de secret avant une preuve** : la sonde ne lit que `/.well-known/escouade`. Un serveur au certificat propre non épinglé répond « {hôte} a son propre certificat. Pour s’y fier, Escouade a besoin du code de prise de son journal, ou de son empreinte. » Le client qui porte les jetons refuse sa poignée de main.
- **Les preuves**, vérifiées contre le certificat présenté à l'instant, avant d'épingler :
  - la ligne du code de prise du journal (`code · empreinte courte`) ;
  - le MAC de `ESCOUADE_CLAIM_KEY` (HMAC-SHA-256 de l'id du serveur et de l'empreinte), quand Escouade a déployé le serveur et posé la clé ;
  - l'empreinte collée, entière ou courte, telle que le journal l'écrit.

  Une preuve fausse : « Cette empreinte n’est pas celle du certificat que présente le serveur : rien n’a été envoyé. Vérifie que c’est bien ton serveur. »
- Les apps de bureau et mobile épinglent sans rien montrer de plus ; un navigateur avertit sur un certificat propre, et Escouade montre la même empreinte pour la comparer (Réglages › Serveurs › le serveur › Certificat, avec l'écran des serveurs).

## La rotation signée

- Le serveur tire une nouvelle paire, signe par l'ancienne clé `escouade/cert-rotation/v1 ‖ id ‖ ancienne empreinte ‖ nouvelle ‖ date`, efface l'ancienne et sert la nouvelle aussitôt. Demandée, sur le serveur d'équipe, par un propriétaire ou un opérateur du serveur (`POST /v2/server/certificate/rotate`, servie avec MT-2 : un administrateur d'une équipe ne tourne pas le certificat de tout le serveur) ou un poste appairé (`rotateCertificate` du serveur d'exécution, jamais un téléphone). Le geste dans l'app vient avec MT-10 et EX-3.
- Le client suit la chaîne publiée **sans rien demander** et remplace son épingle. Une chaîne fausse, ou un certificat changé sans elle : refusé, « Le certificat de {hôte} a changé sans être signé par l’ancien. Ce n’est peut-être pas ton serveur. S’il a été réinstallé, retire-le et ajoute-le de nouveau. »
