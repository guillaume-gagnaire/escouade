# Installer un plugin

Un plugin ajoute à Escouade un thème, un harness, une source du Kanban, un webhook ou des outils. Cette page dit comment l’installer, l’activer projet par projet, lui retirer une permission, lire son journal, le mettre à jour et le désinstaller.

## La vue Plugins

L’icône en forme de pièce de puzzle de la barre des projets, sous les statistiques, ouvre la vue Plugins en plein écran ; un second clic revient au projet. Réglages › Plugins mène au même endroit.

Sa barre latérale :

- **Store** : le catalogue de store.escouade.dev, gardé sur ta machine et cherché sur elle (voir plus bas).
- **Installés** : tous les plugins installés, ceux d’Escouade comme les autres, sous « Ajoutés ». Une ligne par plugin : sa version, « Non vérifié » ou « En développement », la mise à jour trouvée, d’où il vient, les projets où il est actif (une pastille par projet, un cadenas pour un projet privé) et son interrupteur pour toute l’app.
- **Mises à jour** : les versions plus récentes trouvées, leur nombre en ambre.
- **En développement** : les dossiers chargés en place.
- **Les catégories** : Harness, Sources du Kanban, Hébergeurs de code, Thèmes, Notifications, Autorisations, Outils, Langues, tirées de ce que chaque plugin ajoute.

## Installer

Deux boutons en tête de la vue :

- **Depuis un dossier…** : le dossier du plugin, celui de son `escouade-plugin.json`. Escouade n’en copie que le plugin dans ses données (`~/.escouade/plugins/<id>`) : ni son historique git, ni `target/`, ni `node_modules/`, ni ce qu’ignore Git quand le dossier est dans un dépôt, et de `packs/` le seul module de la version du manifeste (`packs/<id>-<version>.wasm`), celui sur lequel tourne un plugin en Rust, sinon son `plugin.wasm`. Un lien n’est jamais suivi. La copie est fixée par l’empreinte SHA-256 de ses fichiers, son module compris, que la fenêtre d’installation montre : une copie modifiée ensuite se charge désactivée, et le dit. Un plugin en Rust sans module construit est refusé, et le refus dit quoi faire.
- **Depuis un dépôt git…** : l’adresse du dépôt et une étiquette (`v1.2.0`). Escouade le clone à cette étiquette seule et le fixe par son commit.

Rien n’est installé tout de suite : le plugin est lu, mis de côté, et la fenêtre d’installation s’ouvre.

## Depuis le store

**Store**, dans la barre latérale, montre le catalogue de [store.escouade.dev](https://store.escouade.dev). Escouade le lit au démarrage puis toutes les 6 heures et le garde sur ta machine : l’en-tête dit quand (« catalogue lu à 10:42 ») et, si le store ne répond pas, montre le catalogue gardé en le disant.

- **La recherche** se fait sur ta machine, sans rien envoyer : le nom, la description, les mots-clés, l’auteur et l’id, sans tenir compte de la casse ni des accents. **Vérifiés seulement** ne garde que les plugins au sceau « Vérifié par Escouade » ; les puces et la barre latérale filtrent par catégorie.
- **Pour <projet>**, en tête : jusqu’à trois plugins qu’Escouade propose d’après ce qu’il voit sur ce poste et dans le projet ouvert, chacun avec sa raison (« vibe est installé sur ce poste », « des clés DEM-… dans les commits de ce dépôt »). Rien n’en est envoyé. « Pas maintenant » écarte une proposition une semaine, « Ne plus proposer » pour de bon.
- **Chaque ligne** dit le sceau de la version proposée ou « Non vérifié », l’auteur, les installations et ce que le plugin demande en une ligne (« Lance un programme », les hôtes, « Un secret », ou « Sans programme »).
- **La page d’un plugin** du store : sa description, ses permissions, ses versions (chacune vérifiée ou non, retirée par son auteur), le résumé de la revue, d’où il vient, et « Signaler sur le store ».

Escouade propose **la dernière version qu’il peut faire tourner** : une version écrite pour une Escouade plus récente est sautée, une version retirée par son auteur aussi.

**Installer** télécharge la version, puis vérifie tout avant d’ouvrir la fenêtre d’installation : `version.json` contre l’empreinte du catalogue, la signature contre les clés publiques qu’Escouade embarque (le store ne peut pas fabriquer un sceau : il n’a pas la clé), l’archive et son module contre `version.json`, le manifeste contre son empreinte. Un écart arrête tout et le dit (« L’archive reçue ne correspond pas à celle que le store a publiée ») : rien n’est installé. Le catalogue, les archives et la liste de révocation passent par **Réglages › Avancé › Réseau** (proxy, certificats du système).

La fenêtre d’installation dit alors « Vérifié par Escouade » et « Signature : vérifiée ici, par l’app » ; pour une version non vérifiée, une bande : « Personne n’a relu cette version. Elle vient du store, son archive est bien celle que l’auteur a publiée, mais rien ne dit ce que fait son programme », et le bouton « Installer quand même ».

**N’installer que des versions vérifiées**, en tête des installés et dans Réglages › Plugins › Sécurité, refuse toute version du store sans sceau, à l’installation comme à la mise à jour. Il vaut aussi pour **les dossiers et les dépôts git** : l’un d’eux n’est accepté que s’il est une version vérifiée du store, le même id, la même version et les mêmes fichiers ; la fenêtre d’installation le dit (« Identique à la v… vérifiée du store »). Sinon, le refus dit pourquoi : coupe le réglage pour l’installer quand même. Le **mode développement** est un geste à part, que le réglage ne couvre pas, et sa fenêtre le dit. Le réglage est allumé pour une nouvelle installation ; la mise à jour vers la 2.2.6 l’allume si aucun plugin tiers n’est installé, et garde ton choix sinon.

**Harness des plugins tiers**, dans Réglages › Plugins › Sécurité : un harness qu’un plugin tiers décrit lance un programme de ton poste hors du bac à sable. Sur « Demander » (le défaut), son premier lancement ouvre une fenêtre qui redit sa commande entière : le programme trouvé, ses arguments, ceux de la reprise et de la version, les variables qu’il ajoute et retire. « Autoriser et lancer » garde ton accord pour cette commande exacte ; une mise à jour du plugin qui la change te la redemande. « Refuser » laisse l’agent arrêté, et sa conversation le dit. Sur « Refuser », aucun harness d’un plugin tiers ne se lance. Les harness des plugins d’Escouade ne demandent rien.

Un plugin installé depuis un dossier ou un dépôt git dont l’id est au store le dit sur sa page, avec « Passer à la v… du store » : la même fenêtre, tes choix gardés.

**Ouvrir dans Escouade**, sur la page d’un plugin de store.escouade.dev, est un lien `escouade://plugin/<id>` : il lance Escouade, ou la ramène au premier plan si elle est ouverte, sur la page du plugin dans la vue Plugins (sa page d’installé s’il l’est déjà). **Un lien n’installe jamais rien** : l’installation reste ton geste, depuis la page, dans la fenêtre qui montre ses permissions. Un lien qu’Escouade ne sait pas lire est dit (« Lien Escouade illisible, rien n’a été fait »), un plugin que le catalogue n’a pas aussi, et rien d’autre ne se passe. L’installeur enregistre le lien auprès du système (Windows, macOS, le `.deb` sous Linux) ; une AppImage l’enregistre elle-même à son démarrage.

> [!NOTE]
> Si tu as accepté les statistiques d’usage, une installation depuis le store est comptée sur le store (`POST /api/v1/installs` : l’id, la version, « install » ou « update », rien d’autre) et dans les statistiques d’Escouade (« plugin installé depuis le store », sans son nom). Sans ton accord, rien ne part.

## Dans le navigateur, sur un serveur

Escouade ouverte dans un navigateur (le [client navigateur](browser-client) d’un serveur lancé avec `--browser`) a la même vue Plugins, sur le rail : les plugins du serveur, leurs réglages, leurs pages, le store et les mises à jour. Les plugins sont installés sur le serveur, et c’est lui qui vérifie le catalogue, les archives et les signatures.

- **Depuis le store** et **depuis un dépôt git** : comme sur le bureau.
- **Depuis un dossier…** montre les dossiers du serveur (pas ceux de ton poste) : choisis celui du plugin, ou tape son chemin, puis « Lire le plugin ». Pour installer un plugin qui est sur ton poste, copie-le d’abord sur le serveur, ou publie-le dans un dépôt git.
- **Charger un dossier…** (le mode développeur) ne se fait pas dans le navigateur, et le dit : un plugin se met au point avec Escouade sur le poste où tu l’écris.
- **Ouvrir dans Escouade**, sur store.escouade.dev, n’arrive pas jusqu’au navigateur : « Copier l’identifiant », puis cherche-le dans le Store de la vue Plugins.
- **Les liens** (« Signaler sur le store », la page du store) s’ouvrent dans un nouvel onglet, sans dire d’où ils viennent (`noopener`, `noreferrer`) ; un lien qui n’est pas en `http` ou `https` ne s’ouvre pas, et c’est dit.

La fenêtre d’Escouade connectée à un serveur fait de même pour « Depuis un dossier… » et « Charger un dossier… ».

## La fenêtre d’installation

Elle dit, avant que rien ne soit installé :

- **qui l’a fait** : son nom, son auteur, sa version, sa licence et son id ;
- **d’où il vient** : le dossier, ou le dépôt et l’étiquette ; sa version et son commit ; son empreinte ; sa signature, « Aucune » hors du store. Un plugin hors du store est **non vérifié** : personne ne l’a relu, et la fenêtre le dit en tête ;
- **ce qu’il ajoute** : ses thèmes, ses harness, ses webhooks, ses réglages…, et où les trouver ;
- **ce qu’il pourra faire**, permission par permission, la plus forte d’abord :

| Permission | Ce que dit la fenêtre |
| --- | --- |
| `run.command` | « Ne démarre pas » : Escouade ne lance plus de programme natif, quelle que soit l’origine du plugin |
| `run.js` | « Tourne dans Escouade, isolé » : un programme en WASM, sans accès au disque hors de son dossier |
| `permissions.decide` | « Décide des autorisations de tes agents », en rouge |
| `permissions.commands` | « Lance des commandes », et lesquelles |
| `permissions.events` | « Reçoit ces événements », et lesquels |
| `permissions.network` | « Se connecte à », et l’hôte : appliqué à un programme `run.js` ou `run.wasm` et aux webhooks, que Escouade n’envoie qu’à ces hôtes |
| `permissions.secrets` | « Garde un secret : », et son nom |

« Installer quand même » installe le plugin ; « Annuler » efface ce qui avait été mis de côté. Un manifeste qui ne tient pas n’ouvre pas la fenêtre : la raison s’affiche en tête de la vue, champ par champ (voir [le manifeste](plugins/manifest)).

## Les plugins d’Escouade

Certaines intégrations d’Escouade sont des plugins, écrits par Escouade, relus et signés sur le store, et dans l’installeur (voir plus bas) : des plugins comme les autres, avec la même page (ce qu’ils ajoutent, leurs permissions, leur journal). Ils tournent en WASM dans Escouade, comme tout plugin. Ils sont actifs partout d’office, sauf dans les projets privés.

| Plugin | Ce qu’il sert |
| --- | --- |
| GitHub | L’hébergeur GitHub (PR, CI, relectures, déploiements) et la source GitHub Issues, sur un seul compte. Voir [les intégrations](integrations). |
| GitLab | L’hébergeur GitLab, gitlab.com et tes instances (merge requests, pipelines, discussions, déploiements). GitLab Issues, sur le même compte. |
| Bitbucket | L’hébergeur Bitbucket Cloud. |
| Gitea / Forgejo | L’hébergeur de Gitea, de Forgejo et de Codeberg. |
| Trello, Linear, Jira, ClickUp | Les sources de tickets du Kanban. Azure DevOps sert à la fois l’hébergeur et Azure Boards. |
| Claude Code, Codex, Copilot CLI, Cursor CLI, Gemini CLI, Mistral Vibe, OpenCode, Antigravity CLI | Les [harness](harness) : chacun fait converser ses agents par un module. |
| ACP | Les [harness ACP décrits](plugins/harnesses) par un plugin, comme Goose. |
| isola | L’environnement de lancement isola, pour les [lancements de test](testing). |
| OpenAI, Groq, Mistral, ElevenLabs, Deepgram | Les services de voix en ligne (voir [Réglages › Voix](settings-voice)). |

- **Les couper** : leur interrupteur, pour toute l’app, ou leur onglet Projets, pour un projet. Rien de ce qu’ils ont fait n’est perdu, et tes choix sont gardés pour quand tu les rallumes.
- **Ce qui se voit** : un hébergeur coupé ou arrêté ne suit plus les PR, et la carte de l’agent comme Réglages › Services connectés le disent ; une source coupée arrête sa synchro, qui dit pourquoi ; un service de voix coupé quitte Réglages › Voix, et la dictée repasse en local ; les agents d’un harness ACP restent, marqués « Harness absent ».
- **Les désinstaller** : comme tout plugin. Une nouvelle version est proposée dans la vue Plugins, jamais installée seule. Un plugin d’un autre auteur ne peut pas prendre leur identifiant (`dev.escouade.*` est réservé) ; il peut servir le même service à côté d’eux, et c’est le compte qui dit lequel le sert.

## Les plugins d’Escouade dans l’installeur

Depuis la 2.2, les plugins d’Escouade arrivent avec l’installeur, signés comme sur le store, et s’installent **sans réseau**. Escouade n’installe que ceux dont ta configuration se sert :

- **un harness** : un compte de ce harness dans Réglages › Comptes et harness, ou un agent sur lui ;
- **une source de tickets ou un hébergeur** : un projet qui l’utilise (sa source, ou le remote de son dépôt), ou un compte de ce service déjà connecté ;
- **un service de voix** : choisi « En ligne » pour la dictée ou la voix, ou dont la clé est gardée ;
- **isola** : un projet avec un `.isola.toml` ;
- **Discord, Slack, Contraste élevé, Règles de l’équipe** : seulement si tu les as déjà.

Ce qu’Escouade ne peut pas lire sûrement (un fichier de réglages abîmé, un projet sur un disque débranché) installe ce qui pourrait servir : une mise à jour ne te fait jamais perdre ce qui marchait.

- **Une mise à jour depuis la 2.1** installe ce que ta configuration utilise, sans un clic. Les autres plugins quittent la liste, leurs réglages gardés.
- **Une première installation** n’installe rien d’office : « Ajouter un compte… » sur un harness installe son plugin, puis ajoute le compte.
- **Plus tard**, le geste qui demande un plugin absent l’installe et le dit (« Plugin Codex installé ») : ajouter un compte, choisir une source ou un harness pour un projet, ajouter un projet, connecter un hébergeur, choisir un service de voix, tester un worktree isola. Pas de fenêtre de plus : le geste vaut accord.
- **La vue Plugins** range les autres sous « Proposés par Escouade » (« Dans l’app, sans téléchargement ») : « Installer » les installe d’un clic. Les listes de choix (harness, sources, hébergeurs, voix) les proposent tous, installés ou non.
- **Un plugin que tu as désinstallé** n’est pas remis au lancement : seulement par un geste qui le demande, ou par « Installer ».

## Activer pour l’app ou par projet

- **Pour toute l’app** : l’interrupteur de sa ligne, ou « Désactiver » sur sa page. Désactivé, rien de lui ne tourne et aucun projet ne le reçoit ; son instance est arrêtée.
- **Par projet** : l’onglet Projets de sa page, une ligne par projet ouvert. Un plugin installé est actif dans chaque projet, **sauf les projets privés** : un projet privé est coupé d’office, et la ligne le dit (« rien ne lui parvient »). L’y activer est un choix fait un par un ; la ligne rappelle alors qu’Escouade ne peut pas empêcher un programme de lire le disque.
- **Un plugin de harness** (Claude Code, Codex, Copilot CLI, Cursor CLI, OpenCode, Gemini CLI, Mistral Vibe, Antigravity CLI, ou un plugin qui décrit un harness) suit la même règle, car son plugin reçoit tout ce que fait l’agent. Coupé pour un projet, le harness n’y est plus proposé, ses agents de ce projet ne démarrent pas et ne reçoivent rien, et le couper arrête ceux qui tournent. Dans un projet privé, le premier agent sur un harness te demande d’abord « Activer … pour ce projet privé ? », avec ce que le plugin recevra et ses permissions : « Activer » l’allume pour ce projet seulement, « Annuler » ne lance rien. Un agent ou un ticket dont le harness est coupé pour son projet le dit sur sa carte, avec « Activer ». Le Kanban, le pilote auto et les outils MCP ne l’activent jamais à ta place : le ticket reste bloqué, avec la raison.

> [!NOTE]
> Un projet qui propose un plugin dans son `.escouade.yml` ne l’installe ni ne l’active jamais seul : c’est toujours la fenêtre d’installation, et ton accord.

## Retirer une permission

L’onglet Permissions de sa page liste ce qu’il peut faire, avec un interrupteur par permission. En retirer une arrête son instance ; la suivante démarre sans elle, et le plugin continue, ou s’arrête s’il ne peut pas. Un secret retiré ne lui est plus donné : `secrets/get` lui répond une erreur pour cette clé. Le programme lui-même ne se retire pas : pour l’arrêter, désactive le plugin.

## Ses réglages et ses secrets

L’onglet Réglages montre les champs qu’il déclare (`contributes.settings`, `contributes.secrets`). Un réglage est gardé avec la liste des plugins installés et lui est donné par `settings/get` ; dans un projet dont le [`.escouade.yml`](escouade-yml) règle le plugin (`plugins.<id>`), la valeur du projet passe devant. Un secret va au trousseau du système, sous un nom à lui (`plugin:<id>:<clé>`) : l’onglet dit seulement s’il est gardé, et « Oublier » l’efface.

## Le journal

L’onglet Journal montre où en est son instance (prêt, en marche, relancé après un plantage, arrêté après trois plantages, arrêté pour sa mémoire…) et les 500 dernières lignes de son journal : ses démarrages, ses arrêts et leur raison, ses plantages, sa sortie d’erreur, ses messages, les appels restés sans réponse et ce qui lui a été refusé. Il est relu toutes les deux secondes, se filtre par genre et se copie en entier. Les secrets qu’il a reçus y sont masqués.

- **Démarrer** lance un plugin qui n’a pas encore tourné (il démarre seul à sa première activation).
- **Relancer** relance un plugin arrêté, ses plantages oubliés.

Le fichier du journal est `~/.escouade/plugin-logs/<id>.log` ([le protocole](plugins/api#le-journal)).

## Les mises à jour

Au démarrage, Escouade cherche une version plus récente de chaque plugin : une étiquette plus haute de son dépôt git, une version plus haute dans le dossier d’où il a été copié, la dernière version compatible du catalogue pour un plugin du store (« v1.3.0 · non vérifiée » quand elle n’a pas de sceau). Ce qu’il trouve est **proposé, jamais installé seul** : « v1.3.0 disponible » sur sa ligne, « Mettre à jour vers la v1.3.0 » sur sa page, la liste dans Mises à jour, et « Tout mettre à jour » en tête des installés.

**Mettre à jour tout seuls**, en tête des installés (et dans Réglages › Plugins › Sécurité), est éteint d’office. Sur « Les plugins d’Escouade » ou « Tous les plugins vérifiés », après chaque recherche (au démarrage, toutes les 6 heures, « Chercher maintenant »), s’installent seules les versions du store vérifiées par Escouade qui ne demandent rien de plus que celle installée : ni permission, ni contribution, ni ligne de harness nouvelle. Le reste reste proposé. Le plugin d’un harness dont un agent est en plein tour attend la fin du tour ; une erreur laisse la version installée et se dit sur la page Mises à jour, qui dit aussi ce qui est parti tout seul dans la journée.

Une mise à jour passe par la fenêtre d’installation, de la version installée à la nouvelle. **Si elle demande plus**, la fenêtre le dit (« ton accord est redemandé ») et marque « nouveau » chaque permission en plus. Tes choix restent : ses projets, les permissions retirées, ses réglages et ses secrets. « Tout mettre à jour » lit d’abord chaque nouvelle version : celles qui sont vérifiées par Escouade et ne demandent rien de plus se confirment ensemble, dans une seule fenêtre. Les autres ont chacune la leur, l’une après l’autre : celles qui demandent plus, et celles que personne n’a relues (une version non vérifiée, ou un plugin venu d’un dépôt ou d’un dossier), avec leur avertissement.

## Le retrait par Escouade

Escouade lit la **liste de révocation** du store au démarrage puis toutes les 6 heures (ou « Relire maintenant », en bas des installés), la vérifie avec ses clés et refuse une liste plus ancienne que la dernière lue ; si le store ne répond pas, il lit sa copie sur escouade.dev. La dernière liste lue s’applique même hors ligne.

- Une version **retirée** est arrêtée et désactivée ; une bande rouge en tête des installés dit laquelle, quand et pourquoi. Escouade ne supprime rien : ses réglages et ses secrets restent là, et « Désinstaller » est sur sa page.
- Une version **dont le sceau est retiré** continue de tourner ; sa page dit pourquoi elle n’est plus vérifiée.

Le sceau d’un plugin installé est revérifié sur ta machine, avec le `version.json` et la signature gardés à l’installation : il tient sans le store.

## Désinstaller

« Désinstaller », sur sa page, arrête son instance et efface son dossier, ses réglages, ses secrets et son journal. La case « Garder ses réglages et ses secrets pour une prochaine installation » les garde : réinstallé, le plugin les retrouve. Un dossier en développement reste où il est.

## Le mode développeur

En développement, « Charger un dossier… » lit le dossier d’un plugin où il est, sans copie ni empreinte, et le relit dès qu’un fichier change. Un plugin en Rust y tourne sur le dernier module que `escouade-plugin build` a écrit pour la version de son manifeste (`packs/<id>-<version>.wasm`), un plugin en JS/TS sur son bundle (`npm run build`) ; un dossier pas encore construit est refusé, et le refus dit quoi lancer. Son journal se lit en direct dans l’onglet Journal, et nomme le fichier chargé à chaque démarrage. C’est la différence avec « Depuis un dossier… », qui installe une copie figée, fixée par son empreinte : reconstruire le dossier ne la change pas, il faut l’installer de nouveau. « Charger un dossier… » suit le dossier lui-même, pour l’écrire. Voir [le manifeste](plugins/manifest) et [le protocole](plugins/api) pour l’écrire.
