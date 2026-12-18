# L'identité d'un plugin et la marche des clés : étude (ESC-958)

Étude du 2026-12-18, sur `release/2.3` (d10093625), pour la 2.3.x. Elle répond aux points E2, E3 et E4 du plan de l'audit de sécurité de la 2.3 (constats SR8D-04, SR8D-05, SR8E-09, SR8F-01 et SR8F-02), qui forment un seul chantier : à qui appartient ce qu'un plugin garde, et comment chaque clé d'Escouade se crée, se range, se change et se retire.

**Aucun code du produit ne change ici.** Le document dit la marche voulue et pourquoi, et la découpe en tickets. Les choix à trancher sont au §6, les gestes de l'utilisateur au §7, les tickets au §8.

## En bref

- **Un plugin est une paire : son id et sa provenance.** Ce qu'il garde (réglages, profils, interrupteurs de projet, commandes et harness approuvés, secrets) appartient à cette paire. Un plugin du même id venu d'ailleurs part de zéro, et l'app lui propose, par un geste, de reprendre ce que l'autre a laissé. C'est la règle de TS-14 (une équipe), dite pour toutes les provenances (§1).
- **La provenance, pas la clé de l'auteur.** Les auteurs n'ont pas de clé à eux, et les clés d'Escouade changent. La provenance est ce que l'utilisateur a choisi : le store, une équipe, un dépôt git, un dossier (§1.1).
- **Sept clés, chacune pour un seul usage** (§2) : la clé de la première main, celle des tiers et de la révocation, la clé de secours du store, la clé de fraîcheur, la clé de mise à jour de l'app, **une clé à part pour les serveurs et le connecteur** (nouvelle), et **une clé de secours de publication, hors ligne** (nouvelle), que l'app et les serveurs acceptent en plus de leur clé de tous les jours.
- **Changer une clé ne coupe plus personne** : chaque programme embarque deux clés, celle de tous les jours et celle de secours ; une version signée par la seconde peut remplacer la première (§3).
- **La liste de révocation n'a que l'âge de sa dernière preuve signée** : une nouvelle liste, ou l'attestation hebdomadaire de fraîcheur. Une réponse sans liste ou une liste déjà vue ne la rajeunit pas. Au-delà de huit jours, l'app le dit (§4).
- **Six gestes de l'utilisateur, dans l'ordre** (§7) : quatre clés à créer (la clé des tiers et la clé de fraîcheur, déjà demandées dans a-84, puis la clé de secours de publication et la clé des serveurs), les choix C1 à C5 à trancher, et un essai de rotation.
- **Sept tickets**, environ 14 h d'agent, 4 h avec plusieurs agents en parallèle, plus un essai de rotation sur une bêta. Ce qui peut rompre : les serveurs et le connecteur installés qui sautent la version de transition (§8).

## 1. L'identité d'un plugin

### 1.1 La provenance

Aujourd'hui une installation note son origine (`Origin` dans `crates/escouade-plugins/src/lib.rs`) : un dossier, un dépôt git à une étiquette, un dossier en développement, l'espace de travail du dépôt, une version du store (avec l'amorce), une version du store d'une équipe. L'étude en tire une **provenance**, plus stable que l'origine : elle ne change pas d'une version à l'autre d'un même plugin.

| Origine | Provenance | Pourquoi |
| --- | --- | --- |
| Store (et l'amorce, et l'espace de travail en développement) | `store` | Le store est l'autorité sur les ids : un id n'y a qu'un titulaire, et la première main n'y vient que du dépôt d'Escouade. Une mise à jour du store garde tout. |
| Store d'une équipe | `team:<id de l'équipe>` | Déjà la règle de TS-14 : un plugin d'équipe ne prend jamais la place d'un autre. |
| Dépôt git | `git:<adresse normalisée>` (hôte et chemin, en minuscules, sans `.git` ni identifiants) | Celui qui tient le dépôt tient le plugin ; une autre étiquette du même dépôt est le même plugin. |
| Dossier copié, dossier en développement | `local:<chemin canonique>` | Le dossier est ce que l'utilisateur a désigné. Un autre dossier peut venir de n'importe qui. |

**Pourquoi pas la clé.** Lier l'identité à la clé qui scelle la version ne marche pas : un plugin tiers sans sceau n'a pas de clé, les auteurs n'en ont pas, et les clés du store changent (§3) sans que le plugin change. La clé reste ce qui dit qu'une version a été relue ; la provenance dit de qui elle vient.

**Ce que le store doit tenir pour cela** : un id n'a qu'un titulaire, et l'espace de noms d'un compte reste lié à ce compte quand il change de nom ou transfère un dépôt. C'est au store (ticket K-3, §8).

### 1.2 Ce qui appartient à la paire

- **Les choix** (`Choices`) : actif ou non, les interrupteurs par projet, les réglages et les réglages par projet, les profils, les permissions retirées, les commandes approuvées, les harness approuvés.
- **Les secrets** : rangés dans le trousseau sous un nom qui porte l'id **et** une empreinte courte de la provenance (`plugin:<id>@<empreinte>:<clé>`). Le plugin ne voit pas ce nom : il demande sa clé, l'hôte compose le nom.
- **Les données gardées à la désinstallation** (« garder mes données ») : rangées avec leur provenance.
- **Les consentements** : un harness décrit ou une commande approuvés pour une provenance ne valent pas pour une autre.

### 1.3 Ce qui se passe quand la provenance change

- **Même id, même provenance** (une mise à jour, une réinstallation) : tout est repris, comme aujourd'hui.
- **Même id, autre provenance** (l'auteur passe de git au store, un dossier déplacé, un autre plugin du même id) : le plugin s'installe **vierge**. Si des données d'une autre provenance existent, la fenêtre d'installation le dit, avec leur provenance et le **nom** des secrets (jamais leur valeur) : « Reprendre ces réglages et ces secrets » ou « Repartir de zéro » (par défaut). Reprendre est un geste ; il réécrit les données sous la nouvelle provenance et efface l'ancienne entrée.
- **Un plugin installé et un autre du même id ne coexistent pas** : comme aujourd'hui, l'installation d'un autre demande de désinstaller le premier.
- **Les fichiers `.escouade.yml`** d'un projet qui proposent un plugin le nomment par son id : rien ne change pour eux ; c'est l'utilisateur qui installe, et la provenance est la sienne.

### 1.4 La migration des plugins installés

Au premier démarrage d'une version qui porte la règle, sur le poste et sur un serveur (`escouade-server` lit les mêmes données) :

1. Chaque plugin **installé** reçoit la provenance de son origine. Ses secrets sont renommés sous cette provenance (lus, réécrits, l'ancien nom effacé seulement une fois le nouveau relu). C'est sans risque : le plugin installé est, de fait, celui que l'utilisateur a choisi.
2. Les données **gardées** d'un plugin désinstallé n'ont pas de provenance connue : elles passent en provenance `inconnue`. À la réinstallation, la fenêtre propose de les reprendre (§1.3), au lieu de les rendre en silence.
3. La migration est notée dans l'état (`version` de l'index), une fois ; une erreur du trousseau laisse l'ancien nom en place et réessaie au démarrage suivant, sans rien perdre.

Rien ne change pour les plugins eux-mêmes ni pour leurs auteurs : le protocole des secrets est le même.

## 2. Les clés

Toutes sont des paires minisign (Ed25519). Les clés publiques sont dans le dépôt et dans les programmes ; les clés secrètes ne sont jamais dans un dépôt, un message, Coolify ou un ticket.

| Clé | Ce qu'elle signe | Où vit la secrète | Mot de passe | Qui signe |
| --- | --- | --- | --- | --- |
| **Première main** (existe) | les sceaux des plugins `dev.escouade.*` | poste de l'utilisateur (`~/.escouade-signing/`), copie hors ligne | non, pour que le chef signe seul après sa revue | le chef d'escouade |
| **Tiers et révocation** (à créer, a-84) | les sceaux des autres plugins ; la liste de révocation | poste, copie hors ligne | oui, tapé à chaque signature | l'utilisateur |
| **Secours du store** (existe) | tout ce que signent les deux précédentes ; la révocation d'une clé du store | hors ligne seulement (clé USB) | oui | l'utilisateur, le jour où une clé est perdue ou volée |
| **Fraîcheur** (à créer, a-84) | l'attestation hebdomadaire « la liste nº N, d'empreinte X, vaut encore au <date> » ; jamais une liste ni un sceau | GitHub, environnement `revocations` (le travail du lundi seul), copie hors ligne | non (signée par un workflow) | le workflow `revocations.yml` |
| **Mise à jour de l'app** (existe) | les installeurs et archives de l'app, chaque signature portant sa version | GitHub, environnement `release` (relecteur requis, depuis ESC-938), copie hors ligne | oui | la release, après l'accord de l'utilisateur |
| **Serveurs et connecteur** (nouvelle) | les archives d'`escouade-server`, d'`escouade-team-server` et d'`escouade-connector`, chaque signature nommant son fichier | GitHub, environnement `release`, copie hors ligne | oui | la release |
| **Secours de publication** (nouvelle) | une version de l'app ou d'un serveur qui change de clé de tous les jours | hors ligne seulement, sur la même clé USB que le secours du store, dans un autre fichier | oui, un autre | l'utilisateur, à une rotation |

Restent hors de cette étude, avec leur marche à elles : les clés d'équipe (TS-14, deux paires par équipe, faites chez un administrateur), la signature Windows (Azure Artifact Signing) et Apple (Developer ID), les clés de l'app mobile (environnement `mobile-release`).

### 2.1 Une clé, un usage

Une signature prouve une provenance, pas une nature. C'est pourquoi chaque clé n'a qu'un usage, et que chaque vérificateur ne croit que les clés de son usage :

- l'app ne prend comme mise à jour qu'une signature d'une clé de mise à jour de l'app, portant la version annoncée (ESC-936) ;
- un serveur et le connecteur ne prennent qu'une signature d'une clé des serveurs, nommant le fichier attendu ;
- la release vérifie, avant de publier, que chaque fichier est signé par la clé de son produit, et jamais par une autre (une garde de plus dans le dernier job) ;
- les rôles des clés du store restent ceux d'ESC-592 (`Role` de `store_keys.rs`), plus la fraîcheur à part (ESC-596).

### 2.2 Où vit la clé de mise à jour

La clé de mise à jour de l'app et celle des serveurs signent dans la release, sur les machines de GitHub, derrière l'environnement `release` et son relecteur requis : chaque publication attend un accord de l'utilisateur. Un environnement protège des autres comptes et des workflows, pas de l'administrateur du dépôt : ce qui couvre ce cas, c'est qu'une clé peut changer sans couper personne (§3). Signer au poste à chaque publication, ou par une clé matérielle, est une option (§6, choix C2), pas la recommandation : elle demande un geste de plus à chaque bêta.

## 3. Changer une clé, et la retirer

### 3.1 Le principe : toujours deux clés publiques

Chaque vérificateur embarque **deux** clés pour un usage : celle de tous les jours et une clé de secours qui n'a jamais servi. Une version signée par la clé de secours est acceptée comme une autre ; elle peut embarquer une nouvelle clé de tous les jours. C'est déjà le cas des sceaux du store (la clé de secours du store) ; l'étude l'étend aux mises à jour.

| Vérificateur | Clés embarquées | Ce qui choisit la clé |
| --- | --- | --- |
| L'app (mises à jour) | mise à jour de l'app + secours de publication | le numéro de clé que porte la signature ; un numéro inconnu est refusé |
| `escouade-server`, `escouade-team-server`, le connecteur, `deploy/install.sh` | serveurs et connecteur + secours de publication | idem |
| L'app (store) | `STORE_KEYS` par rôle, `FRESHNESS_KEYS` | le rôle de la clé ; `keys_revoked` de la liste retire une clé |
| Le store et ses outils | `store/keys/*.pub`, `store/freshness/*.pub` | idem, et `keys_revoked` |

### 3.2 La rotation prévue (sans fuite)

1. Créer la nouvelle paire, la ranger comme l'ancienne.
2. Publier une version, signée par l'**ancienne** clé, qui embarque la nouvelle à côté de l'ancienne.
3. Attendre que les postes l'aient prise (les mises à jour automatiques le font en heures ; Aptabase dit les versions en service).
4. Signer avec la nouvelle ; la version suivante retire l'ancienne de la liste.

Coût : deux versions, rien à faire sur les postes. Pour les clés du store, le même schéma passe par `STORE_KEYS` et `store/keys/` ; les sceaux déjà publiés restent valides tant que leur clé n'est pas dans `keys_revoked`.

### 3.3 La rotation d'urgence (une clé volée ou perdue)

- **Une clé de mise à jour (app ou serveurs).** La clé de secours de publication sort du tiroir : elle signe une version qui embarque une nouvelle clé de tous les jours et ne croit plus l'ancienne. Les postes qui la prennent sont protégés aussitôt. Ceux qui ne l'ont pas encore prise croient l'ancienne clé jusqu'à leur mise à jour : c'est la limite de toute rotation sans service en ligne, et la raison de garder des mises à jour automatiques fréquentes. Puis une nouvelle clé de secours est faite et embarquée à la version suivante (la secours a servi, elle est tenue pour usée).
- **Une clé du store** (première main, tiers et révocation, fraîcheur). La liste de révocation la met dans `keys_revoked`, signée par la clé de secours du store ; l'app, le store et la copie sur escouade.dev cessent de la croire à la lecture suivante. Les sceaux encore valables sont resignés par la nouvelle clé (ou la secours), et une version de l'app embarque la nouvelle. Le store recalcule le sceau qu'il affiche à partir des clés en service et de `keys_revoked`, à chaque changement de l'une ou de l'autre (ticket K-3) : un sceau d'une clé retirée disparaît aussi de la page du plugin.
- **La clé de secours elle-même.** Une version signée par la clé de tous les jours embarque une nouvelle secours. Perdre les deux d'un même usage n'a pas de marche : c'est pourquoi la secours ne revient jamais sur un poste qu'à une rotation, et que sa copie et son mot de passe sont rangés à part.

### 3.4 L'essai de rotation

Une marche qui n'a jamais servi ne sert pas le jour où il le faut. Une fois les deux clés embarquées (K-5, K-6), une bêta est signée par la clé de secours de publication, et on vérifie qu'un poste et un serveur de test la prennent (§7, geste 6).

## 4. La fraîcheur de la liste de révocation

La liste de révocation dit quels plugins perdent leur sceau ou sont arrêtés, et quelles clés ne valent plus. Sa règle d'âge :

- **L'âge de la liste est celui de sa dernière preuve signée** : une nouvelle liste (série plus haute) signée par la clé de révocation ou de secours, ou une attestation de fraîcheur signée par la clé de fraîcheur, qui nomme la série **et** l'empreinte de la liste tenue.
- **Rien d'autre ne la rajeunit** : une réponse sans liste (introuvable, refus, délai, erreur), une liste déjà vue, une attestation d'une autre série ou d'une autre empreinte. L'app garde sa liste et son âge.
- **Les deux sources comptent** (le store et la copie d'escouade.dev) : l'app prend la preuve valable la plus récente de l'une ou de l'autre.
- **Une attestation datée dans le futur** au-delà d'une marge (une heure) est refusée.
- **L'attestation ne se met pas en cache** : `revocations-fresh.json` est servi comme la liste, sans cache (ticket K-3).
- **Ce que l'app fait d'une liste vieille** (choix C4) : au-delà de **8 jours** (l'attestation est hebdomadaire), la vue Plugins dit « Liste de révocation non confirmée depuis N jours » et pourquoi ; au-delà de **30 jours**, les mises à jour automatiques des plugins tiers attendent un geste. Elle n'arrête jamais un plugin pour une liste vieille : un plugin qui tourne ne s'arrête que sur une entrée signée.
- **Tant que la clé de fraîcheur n'est pas embarquée**, l'app ne peut exiger aucune attestation : la règle ci-dessus part avec la clé (K-1 puis K-2), sinon tous les postes verraient l'avertissement.

**La clé de fraîcheur vit dans GitHub**, et c'est voulu : elle signe chaque semaine sans geste. Volée, elle ne peut que prolonger une liste que l'utilisateur a signée, jamais en écrire une. Elle se change comme une clé du store (§3.2) et se retire par `keys_revoked`.

## 5. Les clés des tiers dans l'app et au store

- `third-party.pub` entre dans `store/keys/` et dans `STORE_KEYS` ensemble (le test de `store_keys.rs` refuse l'un sans l'autre) : c'est le ticket K-1, après le geste 1. D'ici là, un tiers ou une liste ne se signent que par la clé de secours du store.
- La page d'un plugin du store, son badge et le catalogue tiennent un sceau pour valable s'il se vérifie par une clé en service, non retirée (K-3). L'app, elle, revérifie déjà à chaque lecture.
- `store/keys/README.md` dit qu'une clé retirée sort du dossier **et** entre dans `keys_revoked` de la liste suivante (K-3).

## 6. Les choix à trancher

| # | Question | Recommandation | Autre option |
| --- | --- | --- | --- |
| C1 | La provenance d'un dossier local : son chemin, ou « ce poste » | **Le chemin canonique**, avec l'offre de reprise quand il change (§1.3) | « Ce poste » : un dossier déplacé garde tout, mais deux dossiers du même id partagent leurs secrets |
| C2 | Où signer les mises à jour de l'app et des serveurs | **Dans la release, environnement `release` avec relecteur** (en place), plus la clé de secours hors ligne | Au poste à chaque publication (mot de passe tapé, puis dépôt des `.sig`), ou plus tard par une clé matérielle : un geste par bêta, et un signataire à écrire pour le matériel |
| C3 | Une clé de secours de publication pour l'app et les serveurs, ou une chacun | **Une seule**, à part de la secours du store, sur la même clé USB | Deux : plus de séparation, un fichier et un mot de passe de plus à ranger |
| C4 | Les seuils de fraîcheur | **8 jours** : avertir ; **30 jours** : les mises à jour automatiques des tiers attendent un geste ; jamais d'arrêt | Avertir seulement |
| C5 | Remplacer la clé de mise à jour de l'app une fois K-5 en service | **Oui**, par la rotation prévue (§3.2), sur une bêta : elle sert depuis la 0.1.4 | Garder la clé actuelle, réservée à l'app après K-6 |

## 7. Les gestes de l'utilisateur, dans l'ordre

Aucun agent ne lit ni n'écrit dans `~/.escouade-signing/` ni sur la clé USB ; l'utilisateur donne seulement les lignes publiques au chef.

| Ordre | Geste | Durée | Ce qu'il débloque |
| --- | --- | --- | --- |
| 1 | **Créer la clé des tiers et de la révocation** (a-84, partie SEC-03) : `npm run plugin-review -- create-key third-party`, mot de passe neuf, copie hors ligne, la ligne publique au chef | 5 min | K-1 ; sceller un tiers et signer une liste sans sortir la clé de secours |
| 2 | **Créer la clé de fraîcheur** (a-84, partie SEC-15) : `create-freshness-key.ts`, le secret dans l'environnement `revocations`, la ligne publique au chef | 5 min | K-1 puis K-2 : l'attestation hebdomadaire, et l'âge de la liste dit vrai |
| 3 | **Trancher C1 à C5** (§6) | 5 min | K-4 (C1), K-5 et K-6 (C2, C3), K-2 (C4), la rotation (C5) |
| 4 | **Créer la clé de secours de publication**, directement sur la clé USB, mot de passe neuf (`npx tauri signer generate -w <clé USB>/escouade-publication-secours.key`) ; donner la ligne publique au chef | 5 min | K-5 et K-6 : l'app et les serveurs croient une seconde clé |
| 5 | **Créer la clé des serveurs et du connecteur**, sur le poste, mot de passe neuf ; la mettre, avec son mot de passe, dans l'environnement `release` (`gh secret set … --env release`), une copie hors ligne ; la ligne publique au chef | 10 min | K-6 : les serveurs et le connecteur ne croient plus la clé de l'app |
| 6 | **L'essai de rotation** : sortir la clé de secours de publication pour signer une bêta de test, puis la ranger | 15 min | La preuve que la marche d'urgence marche (§3.4) ; C5 si retenu |

Les gestes 1 et 2 sont déjà demandés dans « À toi » (a-84) ; 4 et 5 se demandent une fois C2 et C3 tranchés.

## 8. Les tickets

Coûts au rythme des agents (S : environ 1 h, M : environ 3 h d'agent).

| # | Titre neutre | Taille | Attend | Ce qui peut rompre |
| --- | --- | --- | --- | --- |
| K-1 | Embarquer la clé des tiers et la clé de fraîcheur | S | gestes 1 et 2 | rien : les apps d'avant gardent la voie de la clé de secours |
| K-2 | L'âge de la liste de révocation par sa dernière preuve signée ; ce que l'app en dit | S-M | K-1, C4 | un poste qui ne joint ni le store ni escouade.dev voit l'avertissement au bout de 8 jours : c'est voulu |
| K-3 | Le store affiche un sceau d'après les clés en service ; l'attestation sans cache ; un id, un titulaire ; le README des clés | S-M | — (store, site) | un sceau d'une clé retirée quitte la page du plugin : voulu |
| K-4 | L'identité d'un plugin : id et provenance, pour ses choix, ses secrets et ses consentements, et la migration | M | C1 | les données gardées d'un plugin désinstallé demandent un geste à la réinstallation ; un dossier en développement déplacé aussi. Les plugins eux-mêmes ne changent pas |
| K-5 | Deux clés de mise à jour pour l'app, choisies par le numéro de la signature ; la garde de la release | M | geste 4, C2, C3 | rien pour les postes installés (la clé de tous les jours ne change pas) ; une rotation attend que la plupart des postes aient pris cette version |
| K-6 | Une clé à part pour les serveurs et le connecteur, et sa version de transition | M | geste 5, K-5 | **les serveurs et connecteurs installés qui sautent la version de transition** (signée encore par l'ancienne clé, elle embarque la nouvelle) ne se mettent plus à jour seuls : on les réinstalle, ce que l'utilisateur a permis pour les serveurs. Les images Docker ne sont pas touchées |
| K-7 | La marche des clés écrite (`docs/STORE.md` §4.5 et §7, la page des mises à jour du site, `store/keys/README.md`) et l'essai de rotation | S | K-5, K-6, geste 6 | rien |

**L'ordre** : K-3 et K-4 tout de suite (ils n'attendent qu'un choix) ; K-1 dès les gestes 1 et 2, puis K-2 ; K-5 après le geste 4, puis K-6 ; K-7 en dernier. K-3, K-4 et K-5 peuvent tourner en même temps.

**Le total** : sept tickets, environ 14 h d'agent, 4 h en parallèle ; plus les gestes (45 min en tout) et l'essai de rotation. K-2, K-4, K-5 et K-6 partent avec l'app (2.3.x) ; K-3 se livre sans version de l'app ; K-6 rompt les serveurs qui ne suivent pas, et seulement eux.

## 9. Sources

- `docs/STORE.md` §4.5 (la signature, les clés par rôle), §4.6 (la révocation), §7 (la sécurité de bout en bout).
- `store/keys/README.md` ; `crates/escouade-plugins/src/store_keys.rs` (`Role`, `STORE_KEYS`, `FRESHNESS_KEYS`).
- `.github/workflows/revocations.yml`, `store/scripts/create-freshness-key.ts` (ESC-596).
- `.github/workflows/release.yml` (environnement `release`, ESC-938) ; `src-tauri/tauri.conf.json` et `src-tauri/src/updates.rs` (ESC-936).
- `crates/escouade-team/src/signing.rs` (les clés d'équipe, TS-14) ; `Origin` et `hand_of` de `crates/escouade-plugins/src/lib.rs`.
- Les mises à jour des serveurs : `src-tauri/src/server/update.rs`, `crates/escouade-team-server/src/update.rs`, `crates/escouade-connector/src/update.rs`, `deploy/install.sh`.
