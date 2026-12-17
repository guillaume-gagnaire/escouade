---
title: "Le .escouade.yml d'équipe"
subject: "serveur-equipe"
sources: ["docs/TEAM-SERVER.md §6.1, §6.2, §6.5, §6.6, §15.2 (C12-B), §16 (TS-13)","crates/escouade-team/src/settings.rs","src-tauri/src/team_settings.rs, src-tauri/src/teams_settings.rs","Revue de sécurité de la 2.3 (ESC-626), constats SR3-05 et SR3-07 : corrigés par ESC-649"]
tickets: ["ESC-471","ESC-480","ESC-493","ESC-547","ESC-532","ESC-649","ESC-616","ESC-918"]
decisions: [183,186,194,225]
compared: null
---

# Le .escouade.yml d'équipe

Les réglages qu'une équipe recommande et impose à ses membres. Un seul fichier par équipe, **signé** par ses administrateurs, **chiffré** par la clé d'équipe, **jamais dans un dépôt** : il vit sur le serveur d'équipe, que ce dernier ne lit pas.

À ne pas confondre avec **la clé `team` du `.escouade.yml` d'un dépôt** (TS-7, page « .escouade.yml ») : elle dit seulement à quelle équipe le projet appartient (l'adresse du serveur, l'id de l'équipe et du projet, le nom de l'équipe), rien de secret, et n'impose rien.

## Le format

```yaml
version: 1
defaults:              # rang 2 : recommandé ; le dépôt et le poste le changent
  board:
    merge_strategy: squash
enforced:              # rang 5 : imposé
  harnesses.allowed: [claude, codex]          # une borne
  permissions:
    modes: [plan, default, acceptEdits]
  board.on_approve: pr
  telemetry.enabled: false
  proxy.exclusions: ["*.acme.fr"]             # sensible : attend l'accord de chaque poste
proposed:              # ce qui s'exécute : proposé, relu et accepté sur chaque poste
  worktrees:
    setup: [npm ci]
reasons:
  harnesses.allowed: "Seuls les fournisseurs sous contrat DPA."
quorum: true           # facultatif : par défaut, allumé dès qu'il y a deux administrateurs
signers: []            # facultatif : les membres qui signent ; vide, tout administrateur
```

- Les clés sont celles de la **liste unique des stratégies** (`permissions.modes`, `harnesses.allowed`, `telemetry.enabled`, `proxy.url`…) et celles du `.escouade.yml` du dépôt (`board.on_approve`, `git.agent_branch_prefix`, `worktrees.setup`, `launch`…), plus `plugins.install`. On les écrit pointées (`permissions.modes:`) ou en groupes (`permissions:` puis `modes:`).
- Une clé inconnue de cette version d'Escouade est gardée (ce qui n'entre jamais y est cherché), dite, et ne s'applique pas.
- **Un fichier par équipe.** Un projet d'équipe n'a pas encore le sien par-dessus : il viendra avec les groupes des projets gardés (TS-5) et leur clé, signé de la même façon.

## Signé, chaîné, jamais en recul

- Chaque **version** porte son numéro, l'empreinte de la précédente, le nom de son auteur (« Claire Martin », tel qu'il le donne) et l'heure. Elle est scellée sous la clé d'équipe de son époque et **signée par la feuille MLS de l'appareil** d'un administrateur. Elle va dans un flux du serveur à part, qui n'y voit que des octets.
- Une **cosignature** nomme l'empreinte d'une version : l'accord d'un second administrateur.
- Un appareil refuse une version :
  - **non signée**, ou forgée par le serveur (aucune feuille de l'équipe ne l'a signée) ;
  - **signée par qui n'est pas administrateur** à l'époque où elle a été scellée (quand l'appareil a vécu cette époque), ou qui ne l'est plus aujourd'hui (**un administrateur retiré depuis**), ou qui n'est pas dans `signers` ;
  - **rejouée** (une version déjà vue, servie de nouveau) ;
  - **qui recule** (un numéro déjà pris, une version qui cite une version plus récente) ;
  - qui ne suit pas la version en vigueur, ou dont le numéro est pris par une autre passée avant.
- L'appareil garde la chaîne qu'il a choisie et ne la défait jamais. Les administrateurs encore là **cosignent d'eux-mêmes** les versions de la chaîne dont le signataire est parti : un appareil qui arrive après lit toute la chaîne.
- **Un serveur menteur** : l'appareil relit la dernière entrée lue avant de lire plus loin. Disparue (le serveur sert une vieille version), c'est un retour en arrière, sauf si le serveur la déclare retirée par son opérateur, ce que personne de l'équipe ne signe ; changée, une entrée réécrite ; une numérotation qui recule, une anomalie. La lecture s'arrête, l'écran le dit, « Réessayer » relit. Ce qui s'appliquait reste en vigueur.
- Limite : un serveur qui **cache** une version à un appareil qui ne l'a jamais vue ne se voit pas de cet appareil seul.
- Le flux du fichier d'équipe reste à toute l'équipe : personne n'en restreint l'accès sur le serveur (TS-7).

## Le quorum (C12-B)

- Une version qui change une **clé sensible** (ou une valeur qui demande l'accord, comme le mode « auto » ci-dessous), la **liste des signataires** ou le **quorum lui-même** ne vaut qu'avec **deux administrateurs distincts** : deux appareils d'un même administrateur comptent pour un. En attendant, elle est **proposée** : rien n'en s'applique, l'historique dit « En attente d'une seconde signature (1/2) », un autre administrateur la cosigne.
- Le reste (restreindre, une valeur, une commande proposée) passe avec une signature.
- Le quorum est une **option de l'équipe** (`quorum`), **allumée d'office dès qu'il y a deux administrateurs**. Le quorum en vigueur est celui de la version en vigueur.
- **Un seul administrateur** : le quorum ne s'applique pas, une signature suffit pour tout, et l'écran dit « Un seul administrateur : le quorum ne s'applique pas. Nomme un second administrateur pour que deux signatures soient demandées. » Une équipe qui a écrit `quorum: true` avec un seul administrateur ne fait plus passer de clé sensible tant qu'un second n'est pas nommé.

## Les sortes, tenues par le cœur

- **Restreindre** (couper une fonction, réduire une liste permise) : appliqué tout de suite.
- **Valeur** (une branche cible, un préfixe) : appliqué et montré.
- **Sensible** (`proxy.url`, `proxy.exclusions`, `proxy.authorities`) : **en attente de l'accord de chaque membre**, sur son poste, avec ce que cela permet, dit en clair (« Ce certificat permet de lire le trafic TLS d'Escouade »). L'accord porte sur l'empreinte de la valeur : une valeur changée redemande l'accord. Il se retire (« Retirer mon accord »).
- **Le mode « auto » comme mode par défaut des agents (SR3-07)** : `permissions.defaultMode` est une valeur, mais **sa valeur `auto`** (un agent qui ne demande presque rien, l'autopilote sans bac à sable de Copilot) se tient **comme une clé sensible** : sous le quorum, et en attente de l'accord de chaque poste, recommandée comme imposée. D'ici là, le mode du poste reste le sien. **La première fois**, à chaque nouvelle empreinte, une demande arrive dans la boîte « À toi » du membre (« L'équipe Acme veut le mode « auto » pour tes agents ») ; il l'accepte, ou la laisse en attente, dans l'écran des réglages de l'équipe. Un mode plus strict (`plan`, `default`, `acceptEdits`) s'applique comme une valeur.
- **Exécutable** (commandes, hooks, `launch`, tests, installation d'un plugin, serveur MCP, variables d'environnement des agents) : **jamais imposé**. Seulement dans `proposed`, relu et accepté sur chaque poste à son empreinte ; un changement redemande l'accord. Accepté, il s'applique comme une valeur recommandée (rang 2) aux projets de l'équipe.

## Ce qui n'entre jamais, même signé

Une liste écrite dans l'app (`escouade-team::settings::never`), que l'équipe ne change pas. Une version qui en contient une ligne est **refusée entière, à la lecture** (et l'écran de l'administrateur refuse de la signer, en disant pourquoi) :

- `bypassPermissions`, nommé n'importe où, ou permis (`permissions.allowBypass: true`) ;
- une commande qui tournerait sans accord : une clé qui s'exécute hors de `proposed` (`worktrees.setup`, `launch`, `hooks.*`, `agents.env.*`…), ou une proposition marquée acceptée d'avance (`trusted`, `approved`, `autoRun`…) ;
- un plugin installé sans le geste du membre (`plugins.install`, `plugins.required` hors de `proposed`) ;
- un `dev.escouade.*` signé par l'équipe (un espace de noms `dev.escouade…`, ou un `dev.escouade.*` du store de l'équipe à installer) ;
- un projet rendu public par le fichier (`private: false`, `projects.forcePrivate: false`, `….public: true`).

## Où il s'applique

- `enforced` alimente le **rang 5** du verrou, `defaults` le **rang 2** (page « Réglages imposés »). Une borne se croise avec celle du poste géré (il reste ce que les deux permettent), une valeur du poste géré gagne.
- **Une stratégie d'équipe ne vaut que pour les projets de l'équipe** : les modes, les harness, les modèles, l'effort, la clôture et le Remote Control d'un projet, ainsi que les clés du `.escouade.yml` d'un projet (rang 2 sous le fichier du dépôt et le poste, rang 5 par-dessus, refusé quand on le change). Un projet perso n'en reçoit rien.
- Les clés **de l'app** (le réseau, la télémétrie, la voix, les mises à jour, les plugins, les clients MCP extérieurs) n'ont pas de projet : tant que les espaces n'existent pas (TS-4), elles valent pour l'app pendant que le poste est dans l'équipe.
- **Projets de l'équipe sur ce poste** : un projet dont un dépôt est dans la liste des projets de l'équipe se rattache dans « Projets de l'équipe » (page « Les projets de l'équipe »), reconnu à l'adresse de son dépôt ; l'écran des réglages de l'équipe le dit. Pour les autres projets, une case par projet. **Par le dépôt** (TS-7) : un dépôt dont le `.escouade.yml` porte la clé `team` d'une équipe de ce poste (le même id sur le même serveur) montre la bande « Ce projet est de ton équipe Acme, d'après le dépôt » avec « Rattacher à l'équipe » ; le rattachement est toujours le geste du membre, jamais celui du fichier.

## Ce que voit le membre

L'onglet Réglages de la fenêtre de l'équipe les dit en mots, une ligne par réglage (TU-5) ; « Historique » et, pour un administrateur, « Modifier… » ouvrent cet écran à sa place.

- **La bande**, sur toute la largeur de la fenêtre : « L'équipe Acme a changé 2 réglages · Claire Martin, il y a 5 min · Voir », tant que le membre n'a pas vu la version en vigueur ; et « Acme demande ton accord pour 1 réglage » tant qu'une clé sensible ou une commande proposée attend. « Voir » ouvre l'écran et marque la version vue.
- **La version en vigueur** : son numéro, qui l'a signée et quand, ses signatures, ce que l'auteur dit du changement, la règle du quorum.
- **En attente de ton accord** : chaque clé sensible avec sa valeur et ce qu'elle permet ; chaque commande proposée avec son texte et son empreinte ; « Accepter sur ce poste », « J'ai relu, accepter ».
- **Ce que l'équipe impose**, avec la raison écrite par l'administrateur ; **ce qu'elle recommande** ; **les commandes acceptées sur ce poste**.
- **L'historique** : chaque version, son auteur, son état (En vigueur, Remplacée, En attente d'une seconde signature, Refusée : la raison), et son changement (le diff, clé par clé, avec l'ancienne et la nouvelle valeur). Le nombre d'entrées refusées à la lecture.
- Dans les réglages d'un projet de l'équipe, un choix interdit est grisé avec qui l'impose : « Auto · non permis par l'équipe Acme ».

## Ce que fait l'administrateur

- **Proposer une version** : le fichier en YAML, prérempli de la version en vigueur ; « Relire le changement » montre le diff, ce qui ne s'appliquera pas, et si la version attendra une seconde signature ; « Signer et publier » la signe par la clé de cet appareil, sous le nom qu'il donne (gardé pour la fois suivante).
- **Cosigner** la version proposée d'un autre administrateur, depuis l'historique.
- L'éditeur confortable, clé par clé, viendra avec TS-4.

## Les coûts (TS-16)

Trois clés de l'équipe seule (le poste géré n'en a pas), lues par l'app et non par le verrou ni par le fichier d'un projet (page « Les coûts et les quotas de l'équipe ») :

- `costs.grain` (valeur) : `project` d'office, ou `member` (C15) ;
- `costs.budgets` (valeur) : `team`, `projects` (par nom ou id de journal), `members` (par id, ou `*`), en dollars par mois ;
- `costs.stopAutopilot` (restreindre) : au-delà d'un budget, le pilote auto s'arrête.

Imposées (`enforced`) ou recommandées (`defaults`), elles valent pareil : la version imposée passe devant.

## Les bornes de l'Overseer d'équipe (OE-5)

Sept clés de la sorte « restreindre », dans la liste unique des stratégies : le moteur des couches et le verrou (`locks.rs`) les lisent et les croisent comme les autres, sans second chemin. Le poste géré peut les imposer aussi (ADMX, profil MDM, `/etc`) ; entre lui et l'équipe, la plus stricte tient. Elles ne valent qu'imposées (`enforced`) ; une valeur qui élargirait (`enabled: true`, `mayApprove: true`) est ignorée et dite.

- `overseer.enabled` : `false` l'interdit sur les machines de l'équipe ;
- `overseer.projects` : les projets où il agit, par nom ou id de journal (par défaut, ceux que la machine tient) ; hors d'eux il ne voit, ne lance ni ne propose rien ;
- `overseer.maxAgents` : ses agents à la fois, de 1 à 64 (3 sans la clé) ; le plus bas tient ;
- `overseer.budget` : en dollars par mois, ses agents et lui (un compte à forfait compté en équivalent API) ; sans la clé, les budgets de `costs.budgets` suffisent ;
- `overseer.model`, `overseer.engines` : ses modèles et ses harness permis, croisés avec `harnesses.allowedModels` et `harnesses.allowed` de l'équipe ; un modèle se reconnaît par son id ou sa famille (`haiku`) ;
- `overseer.mayApprove` : `false`, il ne valide, ne fusionne, ne pousse, ne pose de tag ni ne publie jamais, même sous la consigne d'un administrateur.

## Les passages vers la machine de l'équipe (SR3-05)

Une clé de l'équipe seule, lue par l'app et non par le verrou ni par le fichier d'un projet (page « Passer un agent à un collègue ») :

- `handoff.machineTakes` (valeur) : à qui une machine de l'équipe en mode serveur prend d'elle-même un agent passé : `admins` d'office (les administrateurs de l'équipe), `members` (tout membre du projet) ou `nobody`. Une autre valeur vaut `admins`. Le reste attend « Prendre » d'un humain de la machine, dans sa boîte « À toi ».

Imposée ou recommandée, elle vaut pareil : la version imposée passe devant.

## Un réglage de plugin (ESC-532)

Choix n° 10 de l'étude du contrat des plugins (ESC-501), tranché le 2026-11-17 : **une valeur simple seulement, jamais un secret ni un profil**.

```yaml
defaults:
  plugins:
    dev.acme.vpn:
      mtu: 1400                         # rang 2 : recommandé
enforced:
  plugins.dev.acme.vpn.routes: 172.16.0.0/12   # rang 5 : imposé
```

- `plugins.<id>.<clé>` (un id de deux mots au moins, puis la clé) a la sorte **valeur** : signée d'une seule signature, sans accord du poste, et ne vaut que pour **les projets de l'équipe**. `defaults` la recommande (rang 2, sous le `.escouade.yml` du dépôt et la valeur de cette machine), `enforced` l'impose (rang 5, par-dessus). Dans `proposed`, elle ne s'applique pas.
- Elle est **jugée contre le manifeste du plugin installé**, là où elle est lue : seulement un réglage simple de portée `project` (`string`, `number`, `boolean`, `select`, sur plusieurs lignes compris) d'une valeur de son type. Un secret, un profil, une valeur importée d'un fichier, un réglage que son auteur garde hors des fichiers (`"repo": false`), un réglage de l'app, une clé que le plugin ne déclare pas ou une valeur d'un autre type sont **refusés avec leur raison** : à « Relire le changement », dans ce qui ne s'appliquera pas (« enforced.plugins.dev.acme.vpn.port refusé : son auteur le garde hors des fichiers partagés (repo: false). Il ne s'appliquera pas. ») ; chez le membre, dans la page Plugins du projet.
- Un plugin qui n'est pas installé sur le poste, ou pas actif dans le projet : la clé est gardée et dite, sans effet ; jamais une offre d'installation.
- Dans la page Plugins d'un projet de l'équipe, un réglage imposé est grisé, avec le cadenas et « Imposé par l'équipe Acme » ; un réglage recommandé dit « Recommandé par l'équipe Acme ». Rien ne passe devant une valeur imposée, et `settings/get { project }` la rend au plugin (page *Les profils d'un plugin et ses réglages d'un projet*).
