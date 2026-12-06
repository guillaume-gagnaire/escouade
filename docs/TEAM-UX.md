# L'équipe dans la fenêtre : partager en un geste (2.3)

ESC-2. Maquettes et captures : [`design/team-2-3/`](../design/team-2-3/README.md). Le fond technique est dans [`TEAM-SERVER.md`](TEAM-SERVER.md).

Ce que l'utilisateur a dit, le 2026-11-29 : « les réglages sont moches et trop cachés, je voudrais par exemple pouvoir simplement partager un projet existant dans une équipe, que ça soit assez transparent ». Et : « Revois les wordings, ça fait trop AI slop ».

## 1. Le parcours voulu

**Partager un projet, administrateur.**

1. Dans le projet ouvert : « Partager avec Acme ». (Le geste vit dans le menu du projet en A, ses réglages en B, la barre de titre en C.)
2. Un aperçu, un seul :
   - les quatre étapes : ajouter à la liste d'Acme, rattacher, inscrire le Kanban, verser ;
   - l'adresse du dépôt, lue de l'`origin` ;
   - ce qui est versé, coché : 23 tickets, la spec, 12 décisions, 3 documents, la mémoire ;
   - qui y a accès ;
   - la ligne « Part chez Acme… / Reste ici… ».
3. « Partager ». Les quatre étapes se cochent.
4. Il reste deux suites, que l'utilisateur fait lui-même :
   - commiter `.escouade.yml`, avec le diff sous les yeux ;
   - retirer `.escouade/tickets/` du dépôt.

**Partager un projet, membre.** Le même bouton dit « Proposer à Acme ».

- Rien ne part.
- Les administrateurs reçoivent la proposition dans « À toi », avec l'aperçu. Ils ont trois gestes : « Accepter », « Restreindre l'accès… », « Refuser ».
- Une fois la proposition acceptée, le poste du membre fait le partage seul, dès qu'il est en ligne.

**L'équipe.** Elle a une place à elle, hors d'« Avancé », avec quatre parties :

- **Membres** : chaque personne, ses appareils (vu il y a…), son rôle (changeable par un administrateur), la demande d'entrée à traiter, les liens ouverts ;
- **Projets** : ceux d'Acme, « Sur ce poste » ou « Cloner », et les propositions des membres ;
- **Réglages** : la version en vigueur, qui l'a signée ; ce qui est imposé (avec la raison) et ce qui est recommandé ; les accords à donner sur ce poste (proxy, commandes) ;
- **Administration**, pour les administrateurs seuls : les coûts du mois par projet, le journal, le coupe-circuit.

**Inviter.**

- On choisit le rôle (Membre, Lecteur, Administrateur), les projets et l'expiration (72 h par défaut).
- « Copier le lien », puis on dit les six mots de vive voix.
- La demande d'entrée revient dans Membres (et dans « À toi ») : « Faire entrer ».

## 2. Les écarts avec aujourd'hui

| Aujourd'hui (2.3.0-beta.8)                                                                                                                                                                                            | Voulu                                                                                                                                                                   |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| L'équipe s'ouvre par Réglages › Avancé › « Serveur d'équipe (aperçu) » › « Ouvrir les équipes… », ou par le menu du « + » s'il y a des projets fermés.                                                                | Une place visible : une tuile du rail (A), le premier groupe des réglages (B), ou le bouton « Partager » et la tuile du rail (C). « Avancé » ne parle plus de l'équipe. |
| Partager demande quatre gestes, à quatre endroits : un administrateur ajoute l'adresse dans « Projets de l'équipe », puis « Rattacher à l'équipe », puis on inscrit le Kanban, puis on le « Verse » depuis le Kanban. | Un geste depuis le projet, un aperçu, « Partager ».                                                                                                                     |
| L'adresse du dépôt se tape à la main.                                                                                                                                                                                 | Elle est lue de l'`origin` du dépôt. Avec plusieurs remotes, on choisit dans l'aperçu.                                                                                  |
| Un membre propose seulement son Kanban, pour un projet déjà dans la liste.                                                                                                                                            | Un membre propose le projet entier ; un administrateur accepte dans « À toi ».                                                                                          |
| La carte de l'équipe montre le nombre de membres.                                                                                                                                                                     | La liste des membres, leurs appareils et leurs rôles, avec le changement de rôle.                                                                                       |
| Réglages › Équipe (dans chaque projet) montre le Kanban partagé, `.escouade.yml` et la mémoire ; les coûts et l'audit sont dans d'autres pages.                                                                       | Les coûts, le journal et le coupe-circuit sont réunis dans Équipe › Administration. La page Équipe du projet garde ce qui est au projet.                                |
| Les réglages de l'équipe se lisent clé par clé, en termes de fichier.                                                                                                                                                 | Une ligne par réglage, en mots : la valeur, la raison, qui l'a écrite ; ce qui attend ton accord est marqué.                                                            |
| Rien ne montre, dans la fenêtre, qu'un projet est partagé.                                                                                                                                                            | La plaque de l'équipe au coin de la tuile du projet (les trois directions), et dans la barre de titre (C).                                                              |
| Des textes qui s'expliquent (« Ce que l'équipe impose et recommande vaut alors pour lui »).                                                                                                                           | Des phrases courtes qui disent le geste et sa suite : « Tu la commites. », « Rien ne part avant « Partager ». »                                                         |

## 3. Les trois directions

### A — La place

L'équipe a sa tuile dans le rail (la plaque « A », avec ce qui attend en pastille). Elle s'ouvre en vue pleine fenêtre : un menu à gauche (Membres, Projets, Réglages, Administration, puis mes projets partagés), la page à droite. « Partager avec Acme… » est dans le menu du projet (barre de titre). Le partage passe par un dialogue.

- **Pour** : une place qu'on retrouve, comme la vue d'ensemble ; la page Équipe a toute la largeur ; le partage est là où l'on cherche ce qu'on fait d'un projet.
- **Contre** : le geste est dans un menu, donc pas visible tant qu'on ne l'ouvre pas ; une tuile de plus dans le rail, par équipe.

### B — Les réglages

« Équipe · Acme » devient le premier groupe des réglages (Membres, Projets partagés, Réglages de l'équipe, Administration). « Partager avec Acme… » est une carte en tête de Réglages › facturation › Équipe ; l'aperçu s'ouvre en place.

- **Pour** : rien de nouveau dans la fenêtre ; le moins de code (la fenêtre des réglages et sa recherche existent) ; tout réglage reste là où on l'attend.
- **Contre** : c'est encore « dans les réglages », ce que l'utilisateur a trouvé caché ; partager un projet n'est pas un réglage ; on n'y voit pas, en travaillant, qu'un projet est partagé.

### C — Le bouton

Un bouton « Partager » dans la barre de titre, pour le projet ouvert, comme dans un éditeur de documents. Il ouvre une bulle :

- avant le partage : « Toi seule », le choix de l'équipe, « Partager avec Acme » et la ligne de ce qui part ;
- « Voir le détail » montre les quatre étapes ;
- après le partage, le bouton devient « Acme » et les visages des membres ; la bulle dit qui a accès et propose « Inviter dans Acme ».

L'équipe s'ouvre dans sa fenêtre, à onglets, et les membres y sont rangés en cartes.

- **Pour** : le geste est toujours visible, à un clic, et dit l'état du projet (personnel ou partagé) ; partager et inviter se font au même endroit ; c'est la forme que tout le monde connaît.
- **Contre** : un bouton de plus dans une barre de titre déjà chargée (à 1024 l'éditeur y perd son libellé) ; la bulle doit rester courte, donc le détail est à un clic ; l'équipe sans projet ouvert n'a pas d'entrée (d'où l'emprunt de la tuile de A).

## 4. Recommandation

**C, avec la tuile de l'équipe dans le rail empruntée à A.**

- C'est la seule direction où « partager » est visible sans le chercher. C'est ce que l'utilisateur a demandé (« assez transparent »).
- L'état du projet se lit en permanence (« Partager » ou « Acme » et ses visages).
- Inviter est à côté de partager : on invite souvent juste après avoir partagé.
- La tuile du rail ouvre la même fenêtre de l'équipe : on y va sans projet ouvert, et ce qui attend (une demande d'entrée, une proposition) s'y voit en pastille.
- B est la moins chère mais garde l'équipe « dans les réglages ».

## 5. Ce que chaque direction demande au cœur

Ce qui existe déjà : la liste chiffrée des projets (`team_project_put`, `team_projects`), le rattachement et la clé `team` (`project_set_team`), le Kanban d'équipe (`project_link_team_board`, `team_project_accept_board`), le versement avec son aperçu (`project_team_pour_preview`, `project_team_pour`), l'invitation et l'entrée (`team_invite`, `team_admit`, `team_refuse`), les réglages (`team_settings*`), les coûts, l'audit et le coupe-circuit (`team_costs`, `team_audit`, `team_breaker_*`), la reconnaissance d'un projet par l'adresse de ses remotes (`team_projects.rs`).

**Commun aux trois :**

- **`team_share_preview(project, team)`** : un seul aperçu. Il donne l'adresse lue des remotes (et les autres, s'il y en a), ce que donne l'aperçu du versement, et le nombre de membres. Il dit aussi ce qui bloque, avec sa raison : projet privé, pas de remote `https://` ou ssh, docs gardés dans le dépôt.
- **`team_share(project, team, choix)`** : enchaîne put, set_team, link_board et pour. Chaque étape doit pouvoir être rejouée sans doublon, et l'avancement est émis étape par étape. Un arrêt au milieu (hors ligne, refus du serveur) laisse un état qui se reprend : « Reprendre le partage ».
- **La proposition d'un projet entier par un membre** : une entrée du flux de l'équipe, à la manière de la proposition de Kanban d'aujourd'hui. Elle porte l'adresse, le nom et ce qui est coché, sans les tickets eux-mêmes. Il faut la lever par « Accepter » ou « Refuser », et la porter dans « À toi » comme une demande. Une fois acceptée, le poste du membre fait `team_share`.
- **La liste des membres** : `TeamView` ne donne que leur nombre. Il faut chaque membre, ses appareils, leur type, leur dernier passage (le jour suffit) et son rôle, lus du journal signé (§3.7 de TEAM-SERVER). Le dernier passage est une métadonnée que le serveur voit déjà ; à vérifier qu'il la rend.
- **Changer un rôle** (`team_set_role`) : une entrée signée du journal. Le serveur refuse déjà de retirer le dernier administrateur (`409 last_admin`).
- **Le rôle Lecteur** : il est prévu par TEAM-SERVER §2.6, mais le poste n'en a pas (`admin`, `member`, `recovery`, `service`). Sans lui, l'invitation n'offre que Membre et Administrateur.
- **La plaque sur la tuile** : l'état « partagé avec » d'un projet, lu à l'ouverture (la clé `team` et le rattachement le donnent).

**A, en plus :** une vue « Équipe » dans la coque (comme la vue d'ensemble), sa tuile dans le rail avec sa pastille (demandes d'entrée et propositions), un raccourci. Rien de plus au cœur.

**B, en plus :** un groupe en tête de la barre des réglages et sa recherche (R8). Rien au cœur.

**C, en plus :** le bouton de la barre de titre (son état par projet, sans appel réseau à chaque ouverture : l'état local suffit) et sa bulle ; la fenêtre de l'équipe à onglets ; la tuile du rail de A. Rien de plus au cœur.

## 6. Le découpage en tickets

Comptés au rythme de Claude Code, avec six agents en parallèle. Ce qui attend l'utilisateur est dit à part.

| #    | Ticket                                                                                                                                                                 | Après       | Taille           |
| ---- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------- | ---------------- |
| TU-1 | Cœur : `team_share_preview` et `team_share`, étapes rejouables, reprise après un arrêt, tests contre un serveur d'équipe de test                                       | —           | 1 agent, ~2 h    |
| TU-2 | Cœur : la liste des membres (appareils, dernier passage, rôle) et `team_set_role` ; le rôle Lecteur s'il est retenu                                                    | —           | 1 agent, ~2 h    |
| TU-3 | Cœur et « À toi » : la proposition d'un projet par un membre, acceptée ou refusée par un administrateur                                                                | TU-1        | 1 agent, ~1 h 30 |
| TU-4 | Interface : le geste « Partager », selon la direction choisie (bouton et bulle en C), l'aperçu, l'avancement, les suites (commit, `git rm`), la plaque sur la tuile    | TU-1        | 1 agent, ~2 h    |
| TU-5 | Interface : la page Équipe (Membres, Projets, Réglages lisibles, Administration) à la place de la fenêtre des équipes ; « Avancé » ne la porte plus ; la tuile du rail | TU-2        | 1 agent, ~2 h 30 |
| TU-6 | Interface : l'invitation (rôle, projets, expiration, lien, six mots) et la demande d'entrée dans Membres et « À toi »                                                  | TU-5        | 1 agent, ~1 h    |
| TU-7 | Textes : relire `team*.ts` en français et en anglais au ton voulu (court, concret, sans phrase qui s'explique)                                                         | TU-4, TU-5  | 1 agent, ~1 h    |
| TU-8 | Doc du site (`team/join`, `team/install`) et captures par l'e2e, à 1440 et 1024, clair et sombre                                                                       | TU-4 à TU-7 | 1 agent, ~1 h 30 |

TU-1 et TU-2 partent ensemble ; les autres suivent. Avec six agents en parallèle, le lot fait environ 6 h de bout en bout.

Ce qui reste à l'utilisateur :

- choisir la direction ;
- dire si le rôle Lecteur entre maintenant ;
- essayer le geste sur son vrai serveur d’équipe avant la bêta qui le porte.

## 7. Ce qui est fait (direction C)

L'utilisateur a choisi C, avec la tuile de A. Le lot TU-1 à TU-8 est versé sur `release/2.3`.

| Voulu (§ 1)                                       | Livré                                                                                                                                                                                                                                                                                                  |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Partager en un geste, administrateur              | Le bouton « Partager » de la barre de titre et sa bulle : ce qui part et ce qui reste, « Voir le détail » (les quatre étapes, l'adresse lue de l'`origin` ou un autre remote, ce qui est versé, l'accès), l'avancement, « Reprendre le partage », les deux suites rendues et jamais faites (TU-1, TU-4). |
| L'état du projet visible                          | Le bouton dit « Acme » et les visages ; la plaque de l'équipe au coin de la tuile du projet (TU-4).                                                                                                                                                                                                    |
| Proposer, membre                                  | « Proposer à Acme » dans la bulle d'un membre, puis « Proposé · en attente », « Accepté · le partage suit » ou « Refusé : raison » ; chez les administrateurs, « À toi » avec « Accepter », « Restreindre l'accès… », « Refuser » ; le poste du membre partage seul une fois accepté (TU-3, TU-8).          |
| L'équipe hors d'« Avancé »                        | La tuile de l'équipe dans la barre des projets, avec sa pastille, ouvre la fenêtre de l'équipe à onglets : Membres, Projets, Réglages en mots, Administration. « Avancé » ne parle plus de l'équipe (TU-5).                                                                                             |
| Les membres, leurs appareils, leurs rôles         | Membres : chaque personne, ses appareils et leur dernier passage, son rôle changeable par un administrateur ; le dernier administrateur garde le sien (TU-2, TU-5).                                                                                                                                    |
| Inviter                                           | « Inviter dans Acme » (bulle d'un projet partagé) et « Inviter… » (Membres) : rôle, projets, durée, « Copier le lien », les six mots en grand ; la demande d'entrée dans Membres et dans « À toi », « Faire entrer » (TU-6).                                                                            |
| Des textes courts                                 | Les textes de l'équipe relus en français et en anglais (TU-7).                                                                                                                                                                                                                                         |
| La doc                                            | `team/join` et `team/install` du site (fr, en) suivent ce parcours ; quatre captures faites par l'e2e (`tests/site-shots/team.spec.ts`) contre un serveur d'équipe de test, à 1440 et 1024, claires et sombres (TU-8).                                                                                   |

**Ce qui reste :**

- **Le rôle Lecteur** : non demandé. L'invitation propose Membre et Administrateur ; le poste n'a pas ce rôle (`admin`, `member`, `recovery`, `service`), ni le serveur.
- **L'éditeur des réglages clé par clé** : l'onglet Réglages les lit en mots, mais « Modifier… » les fait encore écrire en YAML.
- **L'essai sur un vrai serveur d'équipe**, par l'utilisateur, avant la bêta qui porte le lot.
