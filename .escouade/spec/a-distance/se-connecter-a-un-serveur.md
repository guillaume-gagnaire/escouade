---
title: "Ajouter un serveur"
subject: "a-distance"
sources: ["docs/TEAM-MULTI.md (§ 4 « Ajouter un serveur », § 12.5 la transition ; étude ESC-857)","design/team-multi (planche 1-ajouter, captures ajouter, reconnu, execution, erreur)","src-tauri/src/servers/recognize.rs, src-tauri/src/servertrust.rs (la sorte retenue), src/components/settings/AddServer.svelte","src-tauri/src/recognize_tests.rs, src/components/settings/AddServer.test.ts, tests/e2e/add-server.spec.ts","docs/SERVER-UX.md (§ 2 le parcours, § 3 la connexion et ses états, § 4 dire sur quelle machine on est, § 7 S1, S4, S10, S11, S15, § 9, § 10, § 11)","design/server-2-3 (maquettes et captures : x-hote, b-connexion, b-erreur, b-coupure, x-etats, x-version, x-jeton, b-deux)","docs/REMOTE.md, « Le mode serveur », « Le tunnel : SSH d'abord », « Le client, MS-3 (ESC-537) », « La socket Unix, BC-5 (ESC-706) »","docs/BROWSER-CLIENT-STUDY.md, § 4 (ESC-655, choix B3)","src-tauri/src/servers (mod.rs, sshconfig.rs, tunnel.rs, client.rs, https.rs : la porte du poste, EX-3)","src-tauri/src/https_tests.rs, tests/e2e/add-server-https.spec.ts (EX-3)","src-tauri/src/remoteapi (proto.rs, server.rs, devices.rs, pairing.rs)","src/lib/transport.ts, src/lib/servers.svelte.ts, src/components/servers","tests/fixtures/fake-ssh.mjs, tests/e2e/server-connect.spec.ts, src-tauri/src/servers_tests.rs","crates/escouade-model/src/job.rs (le job des tunnels, ESC-541)"]
tickets: ["ESC-871","ESC-878","ESC-876","ESC-873","ESC-875","ESC-537","ESC-539","ESC-541","ESC-654","ESC-706","ESC-732","ESC-977"]
decisions: [212,218,220,289,355,379,392]
compared: null
---

# Ajouter un serveur

Escouade connaît deux sortes de serveurs : le **serveur d'équipe** (Kanban, docs et mémoire partagés avec une équipe ; voir *Le serveur d'équipe*) et le **serveur d'exécution** (`escouade-server`, où tournent les agents quand ce poste est éteint ; voir *Le mode serveur*). On les ajoute au même endroit, par leur seule adresse : **Escouade reconnaît la sorte tout seul**, on ne la demande jamais. Escouade se connecte à ses serveurs **en https seulement** (voir *Prendre la main sur un serveur neuf* pour le certificat propre au serveur) ; plus aucune forme SSH ne sert à joindre ni à ajouter un serveur (décision du 2026-12-11).

Une fenêtre est sur une machine à la fois : **Ce poste** (son cœur est dans l'app) ou un serveur d'exécution. Chaque serveur d'exécution connu est un espace de plus, tenu connecté ; le poste ou le serveur se choisit dans la barre de titre, par la machine et son aiguillage (direction A, ESC-732), et la vue « Partout » les réunit (voir *Les espaces*).

## L'entrée

« Ajouter un serveur » est en tête de Réglages › Serveurs. Le menu du logo de la barre de titre (tant qu'aucun serveur n'est connu), le pied de l'aiguillage, et le menu du « + » de la barre des projets (dès qu'un serveur est connu ou qu'un projet a été fermé) y mènent : ils ouvrent Réglages › Serveurs sur ce geste. Son fil « ‹ Serveurs › Ajouter » ramène à la liste.

À côté, « Installer un serveur » en déploie un neuf sur Coolify et le prend, sans passer par ce champ (voir *Prendre la main sur un serveur neuf*, « Installer un serveur sur Coolify »).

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
- **Un serveur au certificat propre**, sans preuve encore : sa sorte est lue de sa réponse (la marque du certificat ne prouve rien) et l'écran dit qu'il faut le code de prise de son journal ou son empreinte (ou sa clé d'installation, quand il annonce `setup`, ESC-977) ; rien de plus ne lui est demandé, rien de secret ne part.
- **La sorte choisit seulement le parcours** : chaque parcours s'authentifie ensuite par ses moyens.
- **La sorte est retenue** (`server-kinds.json` dans les données de l'app, par origine) : un serveur d'équipe l'est dès qu'une équipe y est créée, rejointe ou ouverte ; un serveur d'exécution l'est quand il est pris ou appairé par son adresse https (EX-3). Un serveur qui répond ensuite comme l'autre sorte est refusé, à la reconnaissance comme à l'ouverture d'une équipe : « Ce serveur répond maintenant comme un serveur d'exécution : retire-le et ajoute-le de nouveau si c'est voulu. » On ne bascule jamais en silence.

## Ce que l'écran montre

- **Reconnu** : le champ reste, en lecture, avec « Modifier » ; une carte dit la sorte (« Serveur d'équipe », « Serveur d'exécution »), l'hôte, le certificat (valable, épinglé, son propre certificat, en local), le protocole, « d'avant /.well-known/escouade » pour un serveur reconnu par ses empreintes, « neuf, sans propriétaire » quand il est à prendre, et la pastille « Reconnu ».
- **La suite** :
  - un **serveur d'équipe** neuf (`claimable`) : « Prendre le serveur » (MT-2, le même écran que pour un serveur d'exécution, sans nom d'espace) ; pris, « Le serveur est à toi », puis « Créer une équipe » et « Rejoindre avec un code » (MT-7) ;
  - un **serveur d'équipe** déjà pris : deux gestes côte à côte (MT-7) : « Rejoindre avec un code », son champ en place (le code d'équipe ou le lien `escouade://` ; un lien d'invitation ouvre « Rejoindre une équipe » dessus), et « Créer une équipe » (sur son adresse, **sans jeton** : le serveur décide si le compte en a le droit, voir *Plusieurs équipes sur un serveur*) ; dessous, « Tu as perdu tes appareils ? Récupérer une équipe avec ta clé de secours… » ;
  - un **serveur d'exécution** : neuf, « Prendre le serveur » (EX-2, voir *Prendre la main sur un serveur neuf*) ; déjà pris, « Ce serveur a déjà un propriétaire » et **« Appairer ce poste »** (EX-3) : le code qu'a créé son propriétaire (Réglages › Appareils de l'espace, « Créer un code »), et, quand il sert son propre certificat, le certificat affiché sous le code (`AB3D-EF5G-HJ6K-MN7P`), comparé avant que le code parte (sans lui, rien ne part). Pris ou appairé, « Le serveur est à toi » ou « Ce poste est appairé », puis **« Ouvrir l'espace »**. Voir *Un serveur d'exécution par son adresse https* plus bas.
- **Une erreur** : un encadré dit ce qui s'est passé et le geste suivant, « Rien n'a été envoyé : ni code, ni clé. » quand une requête est partie, « Modifier l'adresse », et « Réessayer » quand le réseau peut changer quelque chose ; puis « Ce qu'Escouade a essayé », une ligne par étape, cochée ou barrée, avec ce qu'elle a mesuré (« 41 ms », « 404 ») : le nom résolu et la machine qui répond, le certificat, `/.well-known/escouade`, les empreintes des serveurs d'avant.

## Les erreurs

| Cas | Ce qu'on lit, et le geste |
| --- | --- |
| Rien de tapé | « Donne l'adresse du serveur. » |
| L'adresse redirige (ESC-909) | « {hôte} renvoie vers une autre adresse. Escouade ne suit pas les redirections d'un serveur. Donne l'adresse du serveur lui-même. », et où elle renvoie |
| Le fichier des empreintes est illisible sur ce poste (ESC-909) | « Prouve de nouveau {hôte}. » : l'empreinte du journal à coller, ou, pour un certificat public valable, « Continuer avec ce certificat » |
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
- **Ce qui marche** : l'ouverture, la reprise au démarrage, « Partout » et le sélecteur, « Mettre à jour le serveur » (demandé par la clé), « Retirer » (l'appareil révoqué là-bas par la clé, puis l'épingle et la sorte oubliées ici). **Pas encore** : les ports du serveur relayés jusqu'au poste (« Lancement », le retour d'une connexion sur `localhost`) : « Les ports d'un serveur joint par son adresse https ne se relaient pas encore jusqu'à ce poste. »
- **http** : vers `localhost` et `127.0.0.1` seuls, pour le développement ; ailleurs, refusé avant que rien ne parte.
- **Un serveur pris avec EX-2** (son appareil à jeton) rejoint les serveurs au premier lancement : il s'ouvre aussi par la porte, son jeton gardé au trousseau et porté par le cœur seul, au-dessus du TLS épinglé.

## Les serveurs d'exécution connus par SSH (avant EX-6)

SSH ne sert plus à joindre ni à installer un serveur (EX-6, ESC-876) : plus de tunnel `ssh -L`, de lecture de `~/.ssh/config`, d'appairage « le lancer d'ici par SSH », ni de dialogue « Se connecter à un serveur ». Un serveur ajouté avant par un hôte SSH reste lu avec le reste de l'état, sans erreur, mais **n'est plus jamais joint** : l'espace entier et sa ligne de Réglages › Serveurs (« À rajouter ») disent « Ce serveur était joint par SSH, qui n'est plus pris en charge. Rajoute-le par son adresse https. », avec **« Ajouter un serveur »**, qui ouvre ce geste. On le rajoute par son adresse https, on le prend ou on l'appaire, puis « Retirer » oublie l'ancien sur ce poste seul (rien ne le joint plus pour le révoquer là-bas). Les clés SSH de Git restent (voir *Le mode serveur › Les clés SSH du serveur*).

## Le jeton

Un serveur pris ou appairé par son adresse https (EX-3) ne donne **aucun jeton** : le poste s'y présente par sa clé (au trousseau). Un serveur pris avec EX-2 garde son jeton d'appareil **dans le trousseau du poste, un par serveur** ; sans trousseau (Linux), dans un fichier des données de l'app lisible du seul propriétaire, et Réglages › Serveurs le dit. **Jamais dans les réglages ni dans le journal.** La liste des serveurs connus (nom de l'espace, adresse https, nom de ce poste là-bas, version et machine vues, dernier état) est dans les données de l'app, sans jeton.

## Les états

Chaque état dit **ce qui s'est passé**, **ce qui n'a pas changé** (« Rien n'a été changé sur ce poste ni sur le serveur », « Les agents du serveur continuent ») et **le geste suivant**, en français et en anglais. L'écran d'un espace qui ne donne pas son état (à rajouter, injoignable, en cours de connexion) est dans la langue de l'interface choisie **sur ce poste** dès l'ouverture, même sur un système d'une autre langue (ESC-893) ; dès que l'état du serveur arrive, sa langue reprend la main.

| État | Ce qu'il dit, et le geste |
| --- | --- |
| À rajouter (EX-6) | Un serveur connu par SSH seul, jamais joint : « Ce serveur était joint par SSH, qui n'est plus pris en charge. Rajoute-le par son adresse https. » ; « Ajouter un serveur », « Aller sur Ce poste », « Retirer » |
| Pas d'Escouade à cette adresse | « Le serveur ne répond pas comme Escouade. Vérifie qu'il est installé et lancé. », et ce qu'il a répondu |
| Code faux, ou expiré | « Ce code n'est pas le bon. » / « Ce code d'appairage a expiré. Crée un code dans un espace déjà appairé à ce serveur : Réglages › Appareils › « Créer un code ». » / aucun code n'attend, le même geste / « Trop d'essais faux en une minute : le code vaut toujours, réessaie dans une minute. » (ESC-654) |
| Version différente | Les deux versions et le côté à mettre à jour ; pour ce poste, « Mettre à jour Escouade » ; pour le serveur, « Mettre à jour le serveur » (voir *Le mode serveur*) |
| Coupure et reprise | Voir plus bas |
| Accès révoqué | L'espace entier : « Ce poste n'est plus appairé à Travail », quand et depuis quel appareil (ou « depuis le serveur ») ; « Appairer de nouveau » (« Ajouter un serveur » sur son adresse, un nouveau code créé dans un espace déjà appairé : Réglages › Appareils › « Créer un code »), « Aller sur Ce poste », « Retirer Travail de ce poste » |
| Refusé par la stratégie | Avant toute connexion : « Le serveur … est refusé : la stratégie de ce poste ne permet que … » |

## La coupure et la reprise

- La bande de l'espace, en ambre : « Connexion à Travail perdue à 14:32 · Nouvel essai dans 4 s (6ᵉ). Les agents continuent sur le serveur ; ce que tu vois date de 14:32. », avec « Réessayer » et « Aller sur Ce poste ». La machine de la barre de titre passe en ambre avec « reconnexion », la barre d'état dit « Travail · reconnexion dans 4 s ».
- **L'envoi est suspendu**, pas mis en file : la zone de saisie dit « Envoi suspendu jusqu'à la reprise ; ton brouillon est gardé. », le bouton d'envoi est inactif, le brouillon reste.
- À la reprise : l'écran est relu en entier, les terminaux reprennent là où ils en étaient (voir *L'API distante*), « Reconnecté à Travail » s'affiche brièvement.
- Une connexion muette depuis 20 s (un ping sans réponse) est tenue pour coupée.

## Dire sur quelle machine on est

Dès qu'un serveur est connu :

- **La barre de titre** : la plaque (une lettre pour un serveur, un écran pour ce poste) et le nom de l'espace avant le projet, avec son adresse (masquée sous 1100 px de large) ; « Ce poste » sur ce poste. C'est le bouton de l'aiguillage (`aria-haspopup="dialog"`), qui mène aux autres espaces ; dans la fenêtre d'un espace, un `status`.
- **La barre d'état** : « Travail · https://escouade.acme.fr · 38 ms » (la latence d'un aller-retour), ou la reprise en ambre.
- **La barre des projets** : les projets de l'espace ouvert, rien de plus (voir *Les espaces*).
- **Le pied de la barre latérale** : « Travail : » devant le dossier du projet, l'icône d'un serveur.
- **L'en-tête d'un terminal** : « Travail · escouade@vps.example.net ».
- **« Nouveau projet »** : « sur Travail · escouade.acme.internal » et « Les dossiers sont ceux de Travail, pas de ce poste. » ; le sélecteur de dossier du système n'y paraît pas (le chemin se tape ; le navigateur des dossiers du serveur viendra).

## Revenir sur ce poste, Réglages › Serveurs

- Aller d'une machine à l'autre recharge la fenêtre sur l'autre cœur. L'app rouvre sur la dernière machine où était la fenêtre, les connexions de tous les serveurs connus rouvertes.
- **Réglages › Serveurs** (une page de l'app, sur ce poste ; titre « Serveurs », « Les serveurs d'équipe et d'exécution que ce poste connaît. ») : « Ajouter un serveur » en tête, à droite du titre, puis **deux blocs** (MT-7, `docs/TEAM-MULTI.md` § 12.1) :
  - **« Serveurs d'équipe »** (« Kanban, docs et mémoire partagés avec ton équipe ») : un bloc par serveur, ses équipes tirées de celles de ce poste. En tête, son adresse, son état (« Connecté », « Injoignable » avec ce que la lecture a dit, « D'une version d'avant »), « Serveur d'équipe · 2 équipes sur ce poste » et son menu « … » : « Ajouter un appareil à mon compte », « Récupérer une équipe » (sur ce serveur), « Retirer de ce poste » (confirmé : ses équipes et la clé du compte quittent ce poste, le compte les garde ailleurs). Dessous, **ses équipes**, une ligne chacune : la plaque, le nom, la pastille de ce qui attend (« 1 demande »), le rôle et le nombre de membres (« Administrateur · 6 membres »), « Ouvrir » (la fenêtre de l'équipe) ; puis **les demandes de ce compte en attente** (« Lab », « En attente », « Ta demande attend un administrateur », « Voir la demande ») ; enfin **« Créer une équipe »** et **« Rejoindre avec un code »**, qui s'ouvre à la place de la liste (« Serveurs › team.acme.fr », un champ : le code ou le lien). Sans serveur d'équipe : « Aucun serveur d'équipe. Ajoute son adresse, ou colle le lien d'invitation reçu dans « Ajouter un serveur ». » Sur un serveur que ce compte gère : la pastille « Propriétaire » ou « Opérateur », ce qui attend, et **« Gérer le serveur »**, qui s'ouvre à la place de la liste (voir « Le serveur d'équipe », *Gérer le serveur depuis l'app*, MT-10). Un serveur réinstallé que rien n'a signé le dit (« Ce serveur présente un autre certificat ») et prend l'empreinte de son journal. Un code d'équipe ouvre la carte de l'équipe, puis la demande (voir « Plusieurs équipes sur un serveur »).
  - **« Serveurs d'exécution »** (« Tes agents y tournent quand ce poste est éteint ») : les serveurs d'exécution connus, chacun avec sa plaque, son adresse https, « Machine de l'équipe Acme » quand il est entré dans une équipe (lu de son propre cœur), son état (« Connecté » dès que sa connexion est ouverte, qu'il soit l'espace ouvert ou un autre, « Reconnexion », « Pas connecté », « À rajouter », « Pas d'Escouade », « Version différente », « Accès révoqué », « Refusé par la stratégie ») et son geste (« Ouvrir », « Réessayer », « Ajouter un serveur », « Appairer de nouveau », « Aller sur Ce poste ») ; « Retirer », après confirmation. Sous son nom, une ligne : ce que dit son état quand il a un problème ; sinon sa version et quand il a été vu (« Escouade 2.3.0 · vu le … », la version prise de la connexion ouverte quand la liste ne la connaît pas), la latence quand il est l'espace ouvert, puis « Nom de ce poste : « … » ». Une version inconnue n'est pas dite (jamais « Escouade ? »). Une même machine des deux sortes fait deux lignes, chacune sous sa sorte. Sans aucun serveur, un seul encadré dit ce qu'est chaque sorte. En pied de page : « Les jetons des serveurs sont dans le trousseau de ce poste. »
- **Retirer un serveur** : le serveur est prié de révoquer ce poste s'il est joignable (le refus suivant dira « depuis » ce poste), puis le jeton et la ligne sont oubliés ici. Les agents du serveur continuent ; revenir demandera un nouveau code. **Seul ce poste est révoqué** (ESC-892) : les appareils appairés depuis cet espace restent appairés, et la confirmation les nomme quand l'espace répond (« Les appareils appairés depuis cet espace (Coolify https, Pixel 8) restent appairés. »). Un serveur injoignable : « Travail retiré. Serveur injoignable : révoque ce poste depuis un autre appareil, dans Réglages › Appareils. » ; aucun texte ne renvoie à la console.

## Ce que le serveur donne au client

- `/.well-known/escouade` : la sorte, le protocole, s'il est à prendre, son certificat (voir plus haut).
- Le message d'accueil de l'API porte la machine du serveur (son nom et le compte du service).
- `ping` et sa réponse, aussitôt : la latence.
- Le refus d'un jeton porte la version du serveur, et, pour un appareil révoqué, son nom, la date et qui l'a révoqué (le serveur garde une trace des 32 derniers appareils révoqués : nom, date, auteur et empreinte du jeton, jamais le jeton).
- Le refus d'un code dit pourquoi : aucun code n'attend, expiré, faux, trop d'essais faux dans la minute (le code vaut toujours).
- Un appareil peut demander sa propre révocation (« Retirer »).

## La sécurité

- Un serveur est une autre machine : le client n'exécute rien de ce qu'il dit ; ses textes sont montrés ou lus comme des données.
- La politique de contenu de la fenêtre ne lui permet que les WebSockets de `127.0.0.1`.
- Les stratégies imposées du poste valent : `servers.allowed` (des hôtes ou des domaines, `*.acme.internal`) refuse un serveur avant toute connexion, à l'ouverture d'un serveur connu comme au démarrage de l'app.
