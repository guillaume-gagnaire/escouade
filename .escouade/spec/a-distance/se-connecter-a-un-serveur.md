---
title: "Ajouter un serveur"
subject: "a-distance"
sources: ["docs/TEAM-MULTI.md (§ 4 « Ajouter un serveur », § 12.5 la transition ; étude ESC-857)","design/team-multi (planche 1-ajouter, captures ajouter, reconnu, execution, erreur)","src-tauri/src/servers/recognize.rs, src-tauri/src/servertrust.rs (la sorte retenue), src/components/settings/AddServer.svelte","src-tauri/src/recognize_tests.rs, src/components/settings/AddServer.test.ts, tests/e2e/add-server.spec.ts","docs/SERVER-UX.md (§ 2 le parcours, § 3 la connexion et ses états, § 4 dire sur quelle machine on est, § 7 S1, S4, S10, S11, S15, § 9, § 10, § 11)","design/server-2-3 (maquettes et captures : x-hote, b-connexion, b-erreur, b-coupure, x-etats, x-version, x-jeton, b-deux)","docs/REMOTE.md, « Le mode serveur », « Le tunnel : SSH d'abord », « Le client, MS-3 (ESC-537) », « La socket Unix, BC-5 (ESC-706) »","docs/BROWSER-CLIENT-STUDY.md, § 4 (ESC-655, choix B3)","src-tauri/src/servers (mod.rs, sshconfig.rs, tunnel.rs, client.rs, https.rs : la porte du poste, EX-3)","src-tauri/src/https_tests.rs, tests/e2e/add-server-https.spec.ts (EX-3)","src-tauri/src/remoteapi (proto.rs, server.rs, devices.rs, pairing.rs)","src/lib/transport.ts, src/lib/servers.svelte.ts, src/components/servers","tests/fixtures/fake-ssh.mjs, tests/e2e/server-connect.spec.ts, src-tauri/src/servers_tests.rs","crates/escouade-model/src/job.rs (le job des tunnels, ESC-541)"]
tickets: ["ESC-873","ESC-875","ESC-537","ESC-539","ESC-541","ESC-654","ESC-706","ESC-732"]
decisions: [212,218,220,289,355,379,392]
compared: null
---

# Ajouter un serveur

Escouade connaît deux sortes de serveurs : le **serveur d'équipe** (Kanban, docs et mémoire partagés avec une équipe ; voir *Le serveur d'équipe*) et le **serveur d'exécution** (`escouade-server`, où tournent les agents quand ce poste est éteint ; voir *Le mode serveur*). On les ajoute au même endroit, par leur seule adresse : **Escouade reconnaît la sorte tout seul**, on ne la demande jamais. Escouade se connecte à ses serveurs **en https seulement** (voir *Prendre la main sur un serveur neuf* pour le certificat propre au serveur) ; plus aucune forme SSH ne sert à joindre ni à ajouter un serveur (décision du 2026-12-11).

Une fenêtre est sur une machine à la fois : **Ce poste** (son cœur est dans l'app) ou un serveur d'exécution. Chaque serveur d'exécution connu est un espace de plus, tenu connecté ; le poste ou le serveur se choisit dans la barre de titre, par la machine et son aiguillage (direction A, ESC-732), et la vue « Partout » les réunit (voir *Les espaces*).

## L'entrée

« Ajouter un serveur » est en tête de Réglages › Serveurs. Le menu du logo de la barre de titre (tant qu'aucun serveur n'est connu), le pied de l'aiguillage, et le menu du « + » de la barre des projets (dès qu'un serveur est connu ou qu'un projet a été fermé) y mènent : ils ouvrent Réglages › Serveurs sur ce geste. Son fil « ‹ Serveurs › Ajouter » ramène à la liste.

## Le champ

Un seul champ, « Adresse du serveur », avec « Continuer » (ou `Entrée`). Il prend :

- `team.acme.fr`, `escouade.acme.fr:8443`, `https://team.acme.fr` (ce qui suit l'hôte, un chemin, est laissé : la sonde ne vise que l'origine) ;
- en développement seulement, `http://localhost:…` ou `http://127.0.0.1:…` ;
- un lien `escouade://team/…` collé (une invitation).

Sous le champ : « Ce qu'Escouade reconnaît » (Serveur d'équipe, Serveur d'exécution) et « Rien de secret ne part avant que la sorte soit connue. ». Aucune liste d'hôtes de `~/.ssh/config`, aucun port à taper.

## La reconnaissance, dans l'ordre

1. **Un lien `escouade://team/…`** : « Rejoindre une équipe » s'ouvre, prérempli. Aucune requête ne part avant le geste de l'utilisateur. Un autre lien `escouade://` est refusé.
2. **Une adresse web** : `GET https://<hôte>/.well-known/escouade`, par le proxy de l'app, avec la validation du certificat (public, ou propre au serveur : voir *Prendre la main sur un serveur neuf*). Les deux serveurs y répondent sans session : `escouade` (`team` ou `run`), `protocol` et `minProtocol`, `claimable`, `tls` et la chaîne de ses rotations.
3. **Les serveurs publiés avant cette réponse** :
   - un serveur d'équipe d'avant : `/healthz` rend `ok`, et une route `/v1/…` répond un refus CBOR (avec l'en-tête `escouade-protocol` depuis ESC-856 ; sans lui, protocole 1) ;
   - un `escouade-server` servi avec `--browser` : `GET /` porte `<meta name="escouade-served" content="escouade-server">` ;
   - un `escouade-server` sans `--browser` derrière un domaine : la poignée de main de l'API distante sans jeton (`hello` sur `/remote`) répond `welcome` ou `refused`, avec ses protocoles.
4. **Rien de tout cela** : « ce n'est pas un serveur Escouade ».

Une machine qui porte les deux sortes a deux adresses : on ajoute chacune à son tour.

## La sécurité de la reconnaissance

- **La sonde ne porte rien** : ni jeton, ni code, ni cookie, ni nom ; la poignée de main `hello` a un jeton vide. Une forme SSH, ou un nom avant l'hôte (`https://moi@…`), est refusée avant toute requête.
- **La stratégie du poste** (`servers.allowed`) est lue avant toute requête.
- **Un serveur au certificat propre**, sans preuve encore : sa sorte est lue de sa réponse (la marque du certificat ne prouve rien) et l'écran dit qu'il faut le code de prise de son journal ou son empreinte ; rien de plus ne lui est demandé, rien de secret ne part.
- **La sorte choisit seulement le parcours** : chaque parcours s'authentifie ensuite par ses moyens.
- **La sorte est retenue** (`server-kinds.json` dans les données de l'app, par origine) : un serveur d'équipe l'est dès qu'une équipe y est créée, rejointe ou ouverte ; un serveur d'exécution l'est quand il est pris ou appairé par son adresse https (EX-3). Un serveur qui répond ensuite comme l'autre sorte est refusé, à la reconnaissance comme à l'ouverture d'une équipe : « Ce serveur répond maintenant comme un serveur d'exécution : retire-le et ajoute-le de nouveau si c'est voulu. » On ne bascule jamais en silence.

## Ce que l'écran montre

- **Reconnu** : le champ reste, en lecture, avec « Modifier » ; une carte dit la sorte (« Serveur d'équipe », « Serveur d'exécution »), l'hôte, le certificat (valable, épinglé, son propre certificat, en local), le protocole, « d'avant /.well-known/escouade » pour un serveur reconnu par ses empreintes, « neuf, sans propriétaire » quand il est à prendre, et la pastille « Reconnu ».
- **La suite** :
  - un **serveur d'équipe** : tant que les équipes multiples (MT) ne sont pas là, les gestes d'aujourd'hui, côte à côte : « Rejoindre une équipe » (le lien d'invitation) et « Créer une équipe » (avec le jeton de création, l'adresse reprise) ;
  - un **serveur d'exécution** : neuf, « Prendre le serveur » (EX-2, voir *Prendre la main sur un serveur neuf*) ; déjà pris, « Ce serveur a déjà un propriétaire » et **« Appairer ce poste »** (EX-3) : le code qu'a créé son propriétaire (Réglages › Appareils de l'espace, « Créer un code »), et, quand il sert son propre certificat, le certificat affiché sous le code (`AB3D-EF5G-HJ6K-MN7P`), comparé avant que le code parte (sans lui, rien ne part). Pris ou appairé, « Le serveur est à toi » ou « Ce poste est appairé », puis **« Ouvrir l'espace »**. Voir *Un serveur d'exécution par son adresse https* plus bas.
- **Une erreur** : un encadré dit ce qui s'est passé et le geste suivant, « Rien n'a été envoyé : ni code, ni clé. » quand une requête est partie, « Modifier l'adresse », et « Réessayer » quand le réseau peut changer quelque chose ; puis « Ce qu'Escouade a essayé », une ligne par étape, cochée ou barrée, avec ce qu'elle a mesuré (« 41 ms », « 404 ») : le nom résolu et la machine qui répond, le certificat, `/.well-known/escouade`, les empreintes des serveurs d'avant.

## Les erreurs

| Cas | Ce qu'on lit, et le geste |
| --- | --- |
| Rien de tapé | « Donne l'adresse du serveur. » |
| Une forme SSH (`moi@machine`, `ssh://…`) | « Escouade se connecte aux serveurs par leur adresse https. Donne l'adresse web du serveur. » |
| Une adresse `http://` hors `localhost` (ou un autre schéma) | « Escouade ne se connecte qu'en https. Donne l'adresse en https:// du serveur. » |
| Un lien `escouade://` qui n'est pas d'équipe | « Ce lien n'est pas un lien d'équipe. » ; le redemander |
| La stratégie du poste | « La stratégie de ce poste refuse ce serveur. » et ce qu'elle dit |
| Le nom ne se résout pas | « Aucune machine ne porte ce nom. Vérifie l'adresse. » |
| La connexion est refusée ou n'aboutit pas | « team.acme.fr ne répond pas. Le serveur est peut-être arrêté, ou derrière un VPN. » ; « Réessayer » |
| Le proxy refuse | « Le proxy refuse la connexion à team.acme.fr. » et sa raison ; « Réglages › Avancé › Réseau » |
| Le certificat est faux | « Le certificat de team.acme.fr n'est pas valable : Escouade ne s'y connecte pas. » ; jamais de « continuer quand même » |
| Un certificat épinglé changé sans signature | « Le certificat de team.acme.fr a changé sans être signé par l'ancien. » ; s'il a été réinstallé, le retirer et l'ajouter de nouveau |
| Ça répond, mais ce n'est pas Escouade | « team.acme.fr répond, mais ce n'est pas un serveur Escouade. » ; vérifier l'adresse |
| Un serveur d'équipe d'un protocole que cet Escouade ne parle plus | « Ce serveur d'équipe est d'une version d'avant (protocole 1). Son administrateur doit le réinstaller. » |
| Un serveur trop récent, ou trop ancien | « Mets Escouade à jour. », ou « Son administrateur doit le mettre à jour. » |
| Un serveur qui a changé de sorte | « Ce serveur répond maintenant comme un serveur d'… : retire-le et ajoute-le de nouveau si c'est voulu. » |

## Un serveur d'exécution par son adresse https (EX-3, ESC-875)

Pris ou appairé par son adresse, le serveur d'exécution est un espace comme un autre, **sans SSH ni compte sur son hôte** : le poste le joint en wss à son adresse https, son certificat validé (public) ou épinglé (le sien, EX-0), et s'y présente par **sa clé**, jamais par un jeton.

- **L'appareil du poste** est celui de sa clé Ed25519 (la graine au trousseau, la moitié publique celle d'`ESCOUADE_OWNER`) : la prise ou l'appairage le donne au serveur (`desk`), qui ne rend aucun jeton. À chaque connexion le serveur tire un défi (32 octets, 10 s, une fois) ; le poste signe `escouade/desk-proof/v1`, le but (`connect`, `forget`, `update`, `rotate`), le défi, l'adresse jointe, l'empreinte du certificat propre du serveur (`-` pour un certificat public), l'appareil et la version. Le serveur vérifie que l'adresse est celle de la requête (`Host`), qu'aucune page ne la présente (pas d'`Origin`), et la signature par la clé de l'appareil. Une clé révoquée est refusée avec sa trace (« révoqué le … par … ») ; une autre clé, un défi rejoué, une autre adresse ou un autre certificat aussi.
- **La porte du poste** : la fenêtre ne voit ni la clé ni le certificat. Elle se connecte, comme au bout d'un tunnel, à une porte du cœur sur `127.0.0.1` (un port libre, gardé tant qu'il l'est) ; la porte n'accepte que son propre `Host` sur la boucle locale, l'`Origin` de la fenêtre d'Escouade (ou aucun), et un premier message qui porte son secret, tiré pour ce lancement et lu par la fenêtre avec le lien de l'espace (`server_link`). Puis elle joint le serveur (proxy du poste compris), fait la preuve de la clé, et relaie les messages dans les deux sens.
- **Le certificat** : à chaque connexion, avant tout envoi. Changé sans la signature de l'ancienne clé (une réinstallation, ou quelqu'un entre les deux) : refusé, rien n'est envoyé, l'espace reste arrêté sur « certificate » jusqu'à un geste de l'utilisateur. Une rotation signée est suivie sans rien demander.
- **« Renouveler le certificat »** : Réglages › Général de l'espace, pour un serveur au certificat propre. La carte montre l'empreinte épinglée ; le geste, confirmé, demande la rotation par la clé du poste (un poste, jamais un téléphone), puis le poste suit la nouvelle paire et l'épingle. Les autres appareils la suivent à leur prochaine connexion.
- **Ce qui marche comme sur un serveur connu par SSH** : l'ouverture, la reprise au démarrage, « Partout » et le sélecteur, « Mettre à jour le serveur » (demandé par la clé), « Retirer » (l'appareil révoqué là-bas par la clé, puis l'épingle et la sorte oubliées ici). **Pas encore** : les ports du serveur relayés jusqu'au poste (« Lancement », le retour d'une connexion sur `localhost`), qui passent par SSH ; un serveur joint par https le dit.
- **http** : vers `localhost` et `127.0.0.1` seuls, pour le développement ; ailleurs, refusé avant que rien ne parte.
- **Un serveur pris avec EX-2** (son appareil à jeton) rejoint les serveurs au premier lancement : il s'ouvre aussi par la porte, son jeton gardé au trousseau et porté par le cœur seul, au-dessus du TLS épinglé.

## Les serveurs d'exécution connus par SSH, jusqu'à EX-6

Les serveurs d'exécution ajoutés avant par « Se connecter à un serveur » (un hôte SSH, puis un code) **marchent encore** : leur tunnel, leurs états, leur reprise, leur jeton, tout ce qui suit sur cette page. On n'en ajoute simplement plus de nouveaux par SSH ; pour sortir de SSH, on rajoute le même serveur par son adresse https (« Ajouter un serveur »), on le prend ou on l'appaire, puis on retire l'ancien espace. Leur jeton révoqué, « Appairer de nouveau » rouvre le dialogue d'avant sur leur hôte SSH (sans liste d'hôtes ni hôte à changer) : **Connexion**, **Appairage** (le code tapé, ou « le lancer d'ici par SSH »), **L'espace**. L'ordre de la transition (EX-3 : le serveur d'exécution en https ; l'utilisateur le rajoute par son adresse ; EX-6 : le retrait de SSH) est celui de `docs/TEAM-MULTI.md` § 12.5 : rien ne laisse sans accès entre deux étapes.

### Le dialogue d'avant

Pour un serveur ajouté par SSH : la stratégie du poste d'abord (`servers.allowed`), puis **où écoute le serveur**, lu par SSH (voir *Le tunnel*), puis le tunnel, puis la poignée de main sans jeton (Escouade répond ? dans quelle version ?) ; puis l'appairage : « Sur le serveur, lance `escouade-server pair` » (copiable), **ou « le lancer d'ici par SSH »**, qui lance `escouade-server pair` par le même hôte (cherché dans le `PATH`, `~/.local/bin`, `/usr/local/bin`, `/opt/escouade`) et remplit le code. Le code a huit cases (un `group` « Code d'appairage, 8 caractères ») : chaque lettre passe à la case suivante, un collage entier les remplit, `Retour arrière` revient en arrière, une lettre qui ne peut pas être d'un code (0, O, 1, I) n'est pas prise. Puis le nom de l'espace et le nom de ce poste vu du serveur (« DESKTOP-7QK2 · Windows »).

## Le tunnel

- **Où écoute le serveur** (ESC-706) : sans port tapé, le client lance d'abord par le même hôte `escouade-server status --json` (cherché comme `pair`) et en lit la socket du serveur ; **jamais devinée** (`%t` dépend de l'uid du serveur). Un chemin que `-L` ne lirait pas (relatif, un deux-points, un espace, un caractère de contrôle, trop long), un serveur arrêté, sur un port ou trop ancien pour `status` : le port. Un échec de SSH lui-même (une clé d'hôte, un compte refusé, un hôte injoignable) est dit comme le tunnel le dirait. Un port tapé est pris tel quel, sans rien lire.
- Le `ssh` du système (sous Windows, OpenSSH de `System32`, sans console) : `ssh -N -L 127.0.0.1:<port local libre>:<socket du serveur> <hôte>` vers une socket, `ssh -N -L 127.0.0.1:<port local libre>:127.0.0.1:<port du serveur> <hôte>` vers un port, avec la config, l'agent et les `known_hosts` de l'utilisateur. **Escouade ne lit, ne copie ni ne garde aucune clé.**
- **Jamais une clé d'hôte acceptée à la place de l'utilisateur** : `BatchMode=yes` et `StrictHostKeyChecking=yes` sont donnés sur la ligne de commande, qui l'emporte sur la config. Aucun mot de passe n'est tapé. Les mêmes options valent vers une socket.
- **Rien n'écoute ailleurs que sur 127.0.0.1 de ce poste.** Rien n'est envoyé au port local avant que `ssh` dise que la redirection écoute.
- **Le serveur garde sa socket** : la liste des serveurs connus garde le chemin de la socket à côté du port. Quand rien ne répond là en ouvrant l'espace (« Pas d'Escouade »), le client relit une fois où écoute le serveur (il a pu être réinstallé sur l'autre) et réessaie.
- **Surveillé** : sa sortie est lue ; tombé, il est relancé aux délais de la fenêtre (250 ms, 500 ms, 1 s, 2 s, 4 s, puis toutes les 5 s), sur le même port local s'il est libre ; une fin que réessayer ne répare pas (une clé, un compte refusé, une redirection refusée) l'arrête et le dit. Il s'arrête avec l'app. **Chaque serveur connu garde le sien**, ouvert au démarrage de l'app, avec ses propres essais ; aller sur ce poste ne le ferme pas (voir *Les espaces*).
- **Aucun tunnel ne survit à ce qui l'a ouvert** : `ssh` et ce qu'il lance (un `ProxyCommand`) tournent dans un job (un Job object sous Windows, un groupe de process ailleurs), le tunnel de chaque serveur comme chaque port relayé. Ils s'arrêtent ensemble, tout de suite : quand le dialogue se ferme, quand un serveur est retiré, quand la fenêtre quitte le serveur (ses ports relayés), quand ce qui les tient disparaît sans les arrêter, et quand l'app quitte, même pour une mise à jour. Sous Windows, le système arrête aussi le job quand l'app finit sans s'arrêter proprement (plantage, process tué). Le `ssh` qui lance `escouade-server pair` ou `status` suit la même règle.

## Le jeton

Le jeton d'appareil reçu à l'appairage est gardé **dans le trousseau du poste, un par serveur** ; sans trousseau (Linux), dans un fichier des données de l'app lisible du seul propriétaire, et Réglages › Serveurs le dit. **Jamais dans les réglages ni dans le journal.** La liste des serveurs connus (nom de l'espace, hôte SSH, port et socket, nom de ce poste là-bas, version et machine vues, dernier état) est dans les données de l'app, sans jeton.

## Les états

Chaque état dit **ce qui s'est passé**, **ce qui n'a pas changé** (« Rien n'a été changé sur ce poste ni sur le serveur », « Les agents du serveur continuent ») et **le geste suivant**, en français et en anglais.

| État | Ce qu'il dit, et le geste |
| --- | --- |
| Injoignable | « acme-escouade ne répond pas » ; la commande `ssh` et sa sortie ; les causes plausibles (le VPN pour une adresse `.internal`, `.lan`, `.corp`…, le serveur ou son pare-feu, le `HostName` de la config) ; « Copier la commande ssh », « Modifier l'hôte », « Réessayer » |
| Compte refusé | « … refuse la connexion SSH » ; charger sa clé dans l'agent (`ssh-add`) |
| Redirection interdite | « … refuse la redirection » (`AllowTcpForwarding no`), que le refus vienne au démarrage du tunnel ou à la connexion (« open failed: administratively prohibited ») |
| Redirection vers la socket refusée (ESC-706) | « … refuse la redirection vers la socket » (`AllowStreamLocalForwarding no`) ; le repli : « le service sur un port, à lancer sur le serveur », `sh install.sh --port 46480` à copier, puis « Réessayer », qui relit où écoute le serveur et passe par le port. Réessayer seul ne le répare pas : le tunnel n'est pas relancé de lui-même |
| Clé d'hôte inconnue | « Escouade n'accepte pas de clé à ta place : connecte-toi une fois par `ssh <hôte>` » ; « Copier la commande » |
| Clé d'hôte changée | La vérifier avec l'administrateur avant de la remplacer dans `known_hosts` |
| Pas d'Escouade sur le serveur | « escouade-server ne répond pas sur le serveur : est-il installé et lancé ? » (aussi quand l'utilisateur SSH n'est pas celui du service, à qui seul est la socket) |
| Code faux, ou expiré | Sous le code : « Ce code n'est pas le bon. » / « Ce code a expiré : relance escouade-server pair. » / « Trop d'essais faux en une minute : le code vaut toujours, réessaie dans une minute. » (ESC-654 ; un serveur d'avant disait encore « trop d'essais : ce code ne vaut plus ») ; le code se vide, le focus y revient |
| Version différente | Les deux versions et le côté à mettre à jour ; pour ce poste, « Mettre à jour Escouade » ; pour le serveur, « Mettre à jour le serveur » (voir *Le mode serveur*) |
| Coupure et reprise | Voir plus bas |
| Jeton révoqué | L'espace entier : « Ce poste n'est plus appairé à Travail », quand et depuis quel appareil (ou « depuis le serveur ») ; « Appairer de nouveau », « Aller sur Ce poste », « Retirer Travail de ce poste » |
| Refusé par la stratégie | Avant toute connexion : « Le serveur … est refusé : la stratégie de ce poste ne permet que … » |

## La coupure et la reprise

- La bande de l'espace, en ambre : « Connexion à Travail perdue à 14:32 · Nouvel essai dans 4 s (6ᵉ). Les agents continuent sur le serveur ; ce que tu vois date de 14:32. », avec « Réessayer » et « Aller sur Ce poste ». La machine de la barre de titre passe en ambre avec « reconnexion », la barre d'état dit « Travail · reconnexion dans 4 s ».
- **L'envoi est suspendu**, pas mis en file : la zone de saisie dit « Envoi suspendu jusqu'à la reprise ; ton brouillon est gardé. », le bouton d'envoi est inactif, le brouillon reste.
- À la reprise : l'écran est relu en entier, les terminaux reprennent là où ils en étaient (voir *L'API distante*), « Reconnecté à Travail » s'affiche brièvement.
- Une connexion muette depuis 20 s (un ping sans réponse) est tenue pour coupée.

## Dire sur quelle machine on est

Dès qu'un serveur est connu :

- **La barre de titre** : la plaque (une lettre pour un serveur, un écran pour ce poste) et le nom de l'espace avant le projet, avec l'hôte SSH (masqué sous 1100 px de large) ; « Ce poste » sur ce poste. C'est le bouton de l'aiguillage (`aria-haspopup="dialog"`), qui mène aux autres espaces ; dans la fenêtre d'un espace, un `status`.
- **La barre d'état** : « Travail · ssh acme-escouade · 38 ms » (la latence d'un aller-retour), ou la reprise en ambre.
- **La barre des projets** : les projets de l'espace ouvert, rien de plus (voir *Les espaces*).
- **Le pied de la barre latérale** : « Travail : » devant le dossier du projet, l'icône d'un serveur.
- **L'en-tête d'un terminal** : « Travail · escouade@vps.example.net ».
- **« Nouveau projet »** : « sur Travail · escouade.acme.internal » et « Les dossiers sont ceux de Travail, pas de ce poste. » ; le sélecteur de dossier du système n'y paraît pas (le chemin se tape ; le navigateur des dossiers du serveur viendra).

## Revenir sur ce poste, Réglages › Serveurs

- Aller d'une machine à l'autre recharge la fenêtre sur l'autre cœur. L'app rouvre sur la dernière machine où était la fenêtre, les tunnels de tous les serveurs connus relancés.
- **Réglages › Serveurs** (une page de l'app, sur ce poste ; titre « Serveurs », « Les serveurs d'équipe et d'exécution que ce poste connaît. ») : « Ajouter un serveur » en tête, les serveurs d'exécution connus, chacun avec sa plaque, son hôte, son état (« Connecté » dès que sa connexion est ouverte, qu'il soit l'espace ouvert ou un autre, « Reconnexion », « Pas connecté », « Injoignable », « Clé d'hôte inconnue », « Pas d'Escouade », « Version différente », « Jeton révoqué », « Refusé par la stratégie ») et son geste (« Ouvrir », « Réessayer », « Copier la commande », « Appairer de nouveau », « Aller sur Ce poste ») ; « Retirer », après confirmation.
- **Retirer un serveur** : le serveur est prié de révoquer ce poste s'il est joignable (le refus suivant dira « depuis » ce poste), puis le jeton et la ligne sont oubliés ici. Les agents du serveur continuent ; revenir demandera un nouveau code. **Seul ce poste est révoqué** (ESC-892) : les appareils appairés depuis cet espace restent appairés, et la confirmation les nomme quand l'espace répond (« Les appareils appairés depuis cet espace (Coolify https, Pixel 8) restent appairés. »). Un serveur injoignable : « Travail retiré. Serveur injoignable : révoque ce poste depuis un autre appareil, dans Réglages › Appareils. » ; aucun texte ne renvoie à la console.

## Ce que le serveur donne au client

- `escouade-server status --json`, lu par SSH : s'il tourne, sa version, où écoute son API (`api`, `socket`), rien d'autre.
- Le message d'accueil de l'API porte la machine du serveur (son nom et le compte du service).
- `ping` et sa réponse, aussitôt : la latence.
- Le refus d'un jeton porte la version du serveur, et, pour un appareil révoqué, son nom, la date et qui l'a révoqué (le serveur garde une trace des 32 derniers appareils révoqués : nom, date, auteur et empreinte du jeton, jamais le jeton).
- Le refus d'un code dit pourquoi : aucun code n'attend, expiré, faux, trop d'essais faux dans la minute (le code vaut toujours).
- Un appareil peut demander sa propre révocation (« Retirer »).

## La sécurité

- Un serveur est une autre machine : le client n'exécute rien de ce qu'il dit ; ses textes (et ceux de `ssh`, et la réponse de `status --json`) sont montrés ou lus comme des données.
- La politique de contenu de la fenêtre ne lui permet que les WebSockets de `127.0.0.1`.
- Sur une socket (le service d'`install.sh`), les autres comptes de la machine du serveur n'atteignent pas l'API et ne peuvent pas prendre sa place pendant un redémarrage : le tunnel revenu ne donne jamais le jeton du poste à un autre programme qu'à `escouade-server`.
- Les stratégies imposées du poste valent : `servers.allowed` (des hôtes ou des domaines, `*.acme.internal`) refuse un serveur avant toute connexion, à l'ouverture d'un serveur connu comme au démarrage de l'app.
