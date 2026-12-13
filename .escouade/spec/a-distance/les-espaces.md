---
title: "Les espaces"
subject: "a-distance"
sources: ["docs/SERVER-UX.md (§ 5 les espaces, § 6 les trois directions, § 7 S1 à S16, § 8 MS-5, § 10, § 11)","design/server-2-3/maquette.html?d=a et ses captures a-* (a-un, a-deux, a-trois, a-serveur, a-coupure), ?d=b pour « Partout »","design/server-2-3/espaces/ (captures de l'app, avant et après ESC-732)","docs/REMOTE.md, « Plusieurs serveurs pilotés par un seul Escouade », « Les espaces, MS-5 (ESC-539) »","src-tauri/src/servers (mod.rs, window.rs), src-tauri/src/glance.rs","src/lib/spaces.svelte.ts, src/components/servers (TitleMachine, Switcher, Everywhere), src/components/settings/DevicesPage.svelte","src-tauri/src/servers_tests.rs, src-tauri/src/glance_tests.rs, src/components/servers/spaces.test.ts, tests/e2e/spaces.spec.ts"]
tickets: ["ESC-539","ESC-538","ESC-630","ESC-570","ESC-732"]
decisions: [218,285,348,392]
compared: null
---

# Les espaces

Un **espace** par machine : **Ce poste** (son cœur est dans l'app) et chaque **serveur d'exécution** que ce poste connaît (voir *Ajouter un serveur*). Réglages › Serveurs liste les deux sortes, les serveurs d'équipe et les serveurs d'exécution (MT-7) ; un serveur d'équipe n'est pas un espace : ses équipes ont leur tuile dans la barre des projets. Un espace a ses projets, ses agents, ses comptes, ses plugins, ses réglages et son serveur MCP ; rien ne passe de l'un à l'autre. Ce qui est à l'app sur ce poste : les serveurs connus, l'apparence et la langue, la voix, les notifications, les raccourcis, les mises à jour du client.

**Le poste ou le serveur se choisit dans la barre de titre, tout en haut** : c'est l'aiguillage de la direction A de `docs/SERVER-UX.md` (ESC-732, qui remplace pour le placement le choix B « les piles » du 2026-11-18). La machine, premier mot de la barre de titre, est le bouton qui ouvre la vue de tous les espaces ; la barre des projets ne montre que les projets de l'espace ouvert. Ce que B avait apporté reste : la vue d'ensemble devient **« Partout »**, filtrable par espace, et l'on y répond **sans changer d'espace**, avec ses trois garde-fous.

## Un seul espace

Tant que ce poste ne connaît aucun serveur, la fenêtre est celle d'avant : ni machine dans la barre de titre, ni onglet « Partout », et les raccourcis des espaces ne prennent rien. La barre de titre reste sobre : **un clic sur le logo** ouvre un menu court (« Ce poste » et son nom, « Ajouter un serveur… », « Réglages », « À propos d'Escouade »), sans un pixel de plus. « Ajouter un serveur » est aussi en tête de Réglages › Serveurs, et dans le menu du « + » (sous macOS, où les trois boutons de la fenêtre prennent la place du logo).

## Plusieurs connexions

- **Chaque serveur connu garde son tunnel** SSH, ouvert au démarrage de l'app et tenu pendant qu'elle tourne, avec **ses propres essais** (250 ms, 500 ms, 1 s, 2 s, 4 s, puis toutes les 5 s). Un tunnel qui tombe ne touche pas les autres ; aller sur ce poste ne les ferme pas. Un serveur que la stratégie refuse, ou dont ce poste n'a plus de jeton, n'est pas joint, et son état le dit.
- **La fenêtre lit chaque autre espace par une connexion à lui** : une WebSocket de l'API distante par son tunnel (avec sa reprise, comme celle de la fenêtre), ou le cœur de ce poste quand la fenêtre est sur un serveur. Elle lui demande toutes les 3 s ce qui y attend (`space_glance`) : le nombre de demandes, les agents qui attendent (leur première demande, son argument coupé à 400 caractères ; un agent dont le compte est à reconnecter attend aussi, le nom du compte avec lui) et ceux au travail (40 au plus), à part ceux au repos depuis moins d'une heure (20 au plus, non comptés, pour l'onglet Agents du téléphone), les demandes de la boîte « À toi », les couleurs de ses trois premiers projets. Jamais sa conversation ni son état entier.
- **Mémoire** : trois espaces connectés (ce poste et deux serveurs) ajoutent à la fenêtre deux WebSockets et un résumé de quelques kilo-octets par espace, et au poste un processus `ssh` par serveur. La mesure est faite par l'e2e `spaces` et notée dans son bilan.

## La machine de la barre de titre et l'aiguillage

- **La machine** est le premier mot de la barre de titre, avant le projet : sa plaque (un écran pour ce poste, la lettre du nom pour un serveur), son nom (« Ce poste », « Travail »), l'hôte SSH d'un serveur (pas à 1024 px), « reconnexion » en ambre quand il est coupé, puis **le nombre de ce qui attend dans les autres espaces** dans une pastille ambre, et un chevron. C'est un bouton (`aria-haspopup="dialog"`), son nom pour un lecteur d'écran dit l'espace, ce nombre et le raccourci : « Espace : Ce poste. 2 demandes attendent dans les autres espaces. Changer d'espace (Ctrl+²) ». Sa bulle détaille ce nombre espace par espace (« Travail · 2 attendent ») et rappelle `Ctrl ²`.
- **Un clic, ou `Ctrl+²`, ouvre l'aiguillage** sous la machine : un `dialog` « Changer d'espace » (820 px de large au plus), qui contient une `listbox` « Espaces » — une voie par espace, dans l'ordre de `Alt+1`…`Alt+9`. Chaque voie dit sa plaque, son nom, « Ici » pour l'espace de la fenêtre, ce qui y attend (« 2 attendent »), son chemin (« DESKTOP-7QK2 · sur ce poste », ou « ssh acme-escouade · 38 ms », « reconnexion » s'il est coupé), ses projets en petites tuiles, « Fenêtre » et son raccourci (`Alt 2`) ; puis **ses deux premières demandes** (« Autorisation facturation · relances-impayes · Bash : psql … », « Question … »). L'en-tête dit « Espaces · 4 attendent, partout » ; le pied, « Ajouter un serveur », « Gérer les serveurs » et les touches. À 1024 px, les tuiles des projets et « Fenêtre » s'en vont (`Ctrl+Entrée` reste).
- **L'aiguillage ne répond pas** aux demandes (S8) : il mène à l'espace. Le focus est sur la liste, sur la voie de l'espace qui suit celui de la fenêtre (`Ctrl+²` puis `Entrée` y va) ; **les flèches** parcourent les voies (`Début`, `Fin`), **`Entrée`** ou un clic va sur l'espace, **`Ctrl+Entrée`** ou « Fenêtre » l'ouvre dans sa propre fenêtre, **`Échap`** ferme et rend le focus à la machine ; un clic dehors ferme. Un refus en y allant (jeton révoqué, autre version…) mène à Réglages › Serveurs, qui dit pourquoi.
- **Le menu de l'espace**, au clic droit sur la machine (ou la touche menu) : « Aller sur … » pour chaque autre espace (avec son raccourci), « Réessayer » si l'espace ouvert est coupé, « Réglages de … » pour l'espace ouvert d'un serveur (sa page Appareils), « Gérer les serveurs », « Ouvrir dans une fenêtre · … » pour chaque autre espace, et « Retirer … de ce poste… » (Réglages › Serveurs, après confirmation).
- **La barre des projets ne montre que les projets de l'espace ouvert** : ni en-tête d'espace, ni pile. Toutes ses tuiles (la vue d'ensemble, « À toi », les projets, « + », l'aide, les statistiques, les plugins, les réglages) ont la même largeur (36 px) et le même axe ; l'anneau du projet ouvert est un trait autour de la tuile qui ne déplace rien ; la pastille de ce qui attend est à la même place sur un projet et sur « À toi » (5 px au-dessus, 6 px à droite, 16 px de haut). L'e2e `spaces` le mesure à 1440, à 1024 et à 1028 × 779.

## « Partout »

- La vue d'ensemble (`Ctrl+Maj+A`) a, dès deux espaces, des onglets : **« Partout · 3 espaces »** (par défaut), puis un par espace. L'onglet de l'espace ouvert est la vue d'ensemble d'avant ; « Partout » et l'onglet d'un autre espace montrent ce qui attend, espace par espace, l'espace ouvert d'abord. La barre de titre dit alors « Tous les espaces / Vue d'ensemble ».
- **Chaque espace sous sa machine** : sa plaque, son nom, son adresse et sa latence (« escouade.acme.internal · 38 ms »), et « 2 attendent ». Dessous, une ligne par agent qui attend (« Autorisation · Bash : psql … », « Question · … ») puis par agent au travail (ce qu'il fait), et les demandes de la boîte « À toi ».
- **On y répond sans changer d'espace** : une autorisation lisible en entier (ni coupée, ni refusée par défaut, ni un plan) s'accorde par **« Autoriser sur Travail »**, envoyé à ce serveur-là par sa propre connexion. Une question, un plan, une demande coupée ou refusée par défaut se répondent dans leur conversation : « Ouvrir » y mène (la fenêtre passe sur l'espace et ouvre l'agent).

### Les trois garde-fous

1. **La machine est écrite sur chaque demande et sur le geste qui y répond** : chaque ligne porte la plaque et le nom de son espace, le bouton dit « Autoriser sur Travail » (et, pour un lecteur d'écran, « Autoriser sur Travail la demande de relances-impayes »), pour qu'on n'autorise jamais une commande sur le mauvais serveur. **Un espace coupé** est en ambre, « reconnexion » et « ce que tu vois date de 14:32 » dans son en-tête, avec « Réessayer » ; ses lignes sont grisées, **sans aucun geste**.
2. **`servers.aggregateView` à `false`** : « Partout » ne montre d'un serveur de travail que ses nombres (« 2 en attente · 1 au travail »), ni texte ni geste, et « Le détail ne s'affiche que dans Travail » avec « Aller sur Travail ». Un serveur de travail est un serveur de `servers.allowed` quand ce poste en pose la liste, sinon tout serveur ; jamais ce poste. Les textes ne viennent même pas à la fenêtre : elle demande à ce serveur ses seuls nombres. Posée sur un serveur, la stratégie vaut pour lui : son cœur ne donne que ses nombres, quoi qu'on lui demande. **`servers.contentlessNotifications`** retire le texte des notifications d'un serveur de travail : « Un agent attend ta réponse (le détail ne s'affiche que dans Escouade) ».
3. **Rien des espaces ne prend de place dans la barre des projets**, qui ne défile jamais pour eux : ils sont dans la barre de titre, où la machine se tasse à 1024 px sur sa plaque et son nom (l'hôte s'en va), et l'aiguillage tient en 820 px au plus. Mesuré aux deux tailles par l'e2e. (Ce garde-fou était, dans B, celui des piles tassées en plaques.)

## Passer d'un espace à l'autre

- L'aiguillage, « Aller sur … », « Ouvrir » de « Partout », une notification, ou les raccourcis : **`Alt+1`…`Alt+9`** (`⌃1`…`⌃9` sous macOS) pour le n-ième espace, ce poste étant le premier, et **`Ctrl+²`** (la touche sous Échap, `⌃²` sous macOS) pour ouvrir l'aiguillage, ou le fermer. Ils se lisent par la place de la touche (AZERTY compris), jamais avec `Maj` ni AltGr, ni depuis le pavé numérique ; ils valent aussi dans un terminal et dans la vue VS Code, pas dans un dialogue. `Ctrl+1`…`9` restent aux projets. **Une question à l'écran garde `Alt+1`…`9` pour ses options**, comme avant.
- Passer d'un espace à l'autre recharge la fenêtre sur l'autre cœur ; l'app rouvre sur le dernier espace où elle était.

## Un espace dans sa fenêtre

- « Fenêtre » ou `Ctrl+Entrée` dans l'aiguillage, « Ouvrir dans une fenêtre · … » du menu de l'espace : une fenêtre de plus, sur cet espace, avec sa barre de titre et sa machine. **Une fenêtre par espace au plus** : la demander de nouveau ramène la première ; demander l'espace où est déjà la fenêtre principale la ramène. Aller sur un espace qui a sa fenêtre ramène cette fenêtre au lieu de recharger la principale.
- Elle ne lit pas les autres espaces (ni aiguillage ni « Partout ») et ne change pas d'espace : sa machine est un `status`, pas un bouton ; la fermer la ferme (seule la fenêtre principale va dans la zone de notification).

## Les notifications

- Une demande nouvelle d'un autre espace serveur est notifiée par la fenêtre, **son espace en tête** : « Travail · facturation · relances-impayes », « Autorisation · Bash : psql … ». Le son, la notification du système et ce qui se notifie suivent les réglages de ce poste ; la fenêtre au premier plan ne reçoit que le son. Un clic ramène la fenêtre et la mène à l'agent, dans son espace.
- Les notifications du cœur de ce poste disent « Ce poste · … » dès qu'un serveur est connu.

## Réglages de l'espace › Appareils

- Sur un serveur, la page **Appareils** des réglages : les appareils appairés au serveur, avec leur dernier passage et, pour un appareil né d'un autre, « appairé depuis … » ; **ce poste marqué « Ce poste »**, son geste « Se déconnecter » menant à Réglages › Serveurs (où « Retirer » oublie le serveur et le prie de révoquer ce poste, ce poste seul : les appareils nés de lui restent, ESC-892) ; **« Retirer »** un autre appareil, après confirmation : son jeton ne vaut plus, ses connexions se ferment dans les deux secondes. **Les appareils nés de lui partent avec lui**, et la confirmation le dit avant (« Et 1 appareil appairé depuis lui, retiré avec lui : Tablette. »). La trace du serveur dit qui l'a retiré : l'appareil de la connexion de la fenêtre, tel que le serveur le connaît, jamais un nom que la fenêtre donne (voir *L'API distante*, « Qui révoque, qui appaire »).
- **Appairer un appareil** : la page dit de lancer `escouade-server pair` sur le serveur (un code de 10 minutes, pour un seul appareil). Un code ne se crée pas depuis un appareil appairé : le serveur le refuse à un client distant (S5 revu par ESC-630), pour qu'un jeton qui a fuité ne fasse pas naître d'autres appareils ; les appareils « poste » de MO-4 y auront droit.

## Ce que le serveur sert pour les espaces

Commandes servies (`remoteapi/list.rs`) : `space_glance` (ce qui attend, `counts` pour les seuls nombres), `remote_devices` (avec `pairedBy`), `remote_device_revoke` (l'id seul), `remote_pair_code` (refusée à un client distant, avec sa raison). Commandes du bureau : `server_links`, `server_link` d'une fenêtre d'espace, `server_retry` d'un espace, `space_window`, `space_notify`.

## Avec ce qui change de machine (ESC-538)

- **Les ports relayés** d'un serveur (un serveur de test, le retour d'une connexion de compte) appartiennent au serveur où est la fenêtre : ils s'arrêtent quand elle va sur un autre espace, revient sur ce poste ou que l'app se ferme. Les tunnels des espaces, eux, restent.
- **Ce que publie le serveur où est la fenêtre** (une notification, un son, le compte de ce qui attend) vient de la connexion de la fenêtre et se montre nommé par son espace. Ce que publient les autres serveurs n'est pas repris de leur connexion : leurs demandes nouvelles sont notifiées par la lecture de « Partout », nommées par leur espace. Rien n'est donc notifié deux fois, ni sous le nom d'un autre espace.

## Appareils : la portée, « Créer un code », « Appairer un téléphone » (ESC-570)

Depuis ESC-570, le point « Appairer un appareil » de la page Appareils (ci-dessus) est remplacé par ce qui suit : les appareils « poste » qu'il annonçait sont là.

- **Chaque appareil dit sa portée**, d'un mot à côté de son nom : « Poste » (tout ce que fait Escouade sur ce serveur) ou « Téléphone » (la boîte « À toi », les réponses, les conversations et le Kanban : ni terminal, ni fichiers, ni secrets, ni plugins, ni appareils, ni réseau) ; le détail au survol. L'icône suit la portée, non plus le nom.
- **« Créer un code »** : le client de bureau, appareil de la portée poste, crée un code de 10 minutes pour un seul appareil, montré avec son heure de fin (« Code : ABCD-EFGH · valable jusqu'à 10:42 »), à donner à « Ajouter un serveur » (par son adresse https, avec EX-3) ; l'appareil né est un poste, appairé depuis ce poste : révoqué avec lui quand un autre appareil révoque ce poste, mais gardé quand ce poste s'en va de lui-même (« Retirer » l'espace, ESC-892).
- **« Appairer un téléphone »** : le QR code du tunnel du téléphone du serveur (voir *Le tunnel du téléphone*), dix minutes, un téléphone.
- Un **téléphone** ne crée ni code ni QR : le serveur le refuse par sa portée. `escouade-server pair` (`--qr` pour un téléphone) fait de même sur le serveur.
