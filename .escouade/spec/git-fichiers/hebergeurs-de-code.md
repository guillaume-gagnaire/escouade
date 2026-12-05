---
title: "Hébergeurs de code"
subject: "Git & fichiers"
sources: ["docs/SPEC.md","plugins/gitlab/README.fr.md","plugins/gitlab/docs/fr/","tests/fixtures/forges/gitlab/README.md","docs/TODO-2.2.md (Hébergeurs de code)","plugins/gitea/README.fr.md","plugins/gitea/docs/fr/","tests/fixtures/forges/gitea/README.md","docs/TODO-1.8.md","src-tauri/src/telemetry.rs","design/pr-2-3/README.md","docs/TODO-2.3.md (Les PR dans Escouade)","src-tauri/src/prwrite.rs","plugins/github/src/pulls.rs"]
tickets: ["ESC-54","ESC-55","ESC-56","ESC-58","ESC-70","ESC-241","ESC-212","ESC-57","ESC-67","ESC-345","ESC-69","ESC-367","ESC-383","ESC-452","ESC-474","ESC-488","ESC-494","ESC-536","ESC-648"]
decisions: [104,166,187,196,221,252,334]
compared: null
---

## Ce que c'est

Escouade reconnaît chez quel hébergeur est le dépôt distant d'un projet : GitHub (github.com, GHE.com, GitHub Enterprise Server), GitLab, Bitbucket Cloud, Gitea / Forgejo (Codeberg compris) ou Azure DevOps. Elle s'y connecte par un compte, pour ouvrir et suivre les pull requests et leur CI (voir *Pull requests*, et *Validation* pour celles d'un ticket). Chaque hébergeur déclare ce qu'il sait faire (brouillon, auto-merge, checks, journaux de jobs, relectures, fils, déploiements, stratégies de merge) ; l'interface ne propose que cela. Une PR s'appelle « MR » sur GitLab, « PR » ailleurs.

## Comportement

### Reconnaître le dépôt d'un projet

- Le dépôt distant d'un projet est celui que suit sa branche cible, sinon `origin`, sinon le seul.
- Adresses lues : https, http, ssh (`ssh://`, `git+ssh://`), `git://` et la forme scp (`git@hôte:chemin`), avec utilisateur ou jeton, port, `.git` ou non.
- L'hôte donne l'hébergeur : github.com et `ssh.github.com`, `*.ghe.com` ; gitlab.com et `altssh.gitlab.com` ; bitbucket.org et `altssh.bitbucket.org` ; codeberg.org et gitea.com. Sinon, le compte connecté pour cet hôte (son port https ou ssh à part).
- Le chemin donne propriétaire et dépôt (GitHub, Gitea), workspace et dépôt (Bitbucket), ou groupes, sous-groupes et projet (GitLab).
- Azure DevOps : `https://[<org>@]dev.azure.com/<org>/<projet>/_git/<dépôt>` (`<org>/_git/<dépôt>` quand le projet porte le nom du dépôt), `https://<org>.visualstudio.com/[DefaultCollection/]<projet>/_git/<dépôt>` (gardé comme `https://dev.azure.com/<org>`), ssh `git@ssh.dev.azure.com:v3/<org>/<projet>/<dépôt>` (et `vs-ssh.visualstudio.com`), et ceux d'un Azure DevOps Server (`https://serveur/tfs/<collection>`, `[tfs/]<collection>/<projet>/_git/<dépôt>`, https ou ssh). Les espaces encodés (`%20`) sont décodés.

### Comptes

- Un compte par instance (son hôte, port compris), plusieurs par hébergeur. Sur Azure DevOps, un compte par organisation (ou collection), un par hôte.
- Celui de github.com est aussi le compte de GitHub Issues : le connecter ou le déconnecter d'un côté le fait de l'autre (voir *Intégrations*).
- Le jeton est gardé dans le trousseau du système, sous `forge:<hôte>`, avec les mêmes règles que les jetons des intégrations (voir *Intégrations*).
- Jeton vide : celui de la CLI de l'hébergeur, demandé quand il sert (`gh auth token --hostname <hôte>`, `glab auth status --show-token --hostname <hôte>`). Sur dev.azure.com, celui du CLI `az` (`az account get-access-token --resource 499b84ac-1321-427f-aa17-267ca6975798`), redemandé cinq minutes avant qu'il expire.
- Bitbucket Cloud : l'e-mail du compte Atlassian et un jeton d'API à scopes. Azure DevOps : un jeton d'accès personnel, droits demandés `vso.code_write`, `vso.build_execute`, `vso.work_write`, créé sur `<organisation>/_usersSettings/tokens`. Gitea / Forgejo : un jeton d'accès à scopes (`write:repository`, `write:issue`, `read:user`), créé sur `/user/settings/applications` de l'instance.
- L'adresse est en https (http seulement vers cette machine). API : api.github.com, `api.<nom>.ghe.com`, `/api/v3` d'un GitHub Enterprise Server ; `/api/v4` de GitLab (gitlab.com ou l'adresse de l'instance, chemin compris : `https://acme.dev/gitlab/api/v4`) ; api.bitbucket.org/2.0 ; `/api/v1` de Gitea et de Forgejo ; dev.azure.com. `ESCOUADE_GITHUB_API`, `ESCOUADE_BITBUCKET_API` et `ESCOUADE_AZURE_DEVOPS_API` remplacent l'adresse publique.
- La vérification d'un compte lit qui il est : sur Azure DevOps, l'e-mail du compte de l'organisation, sinon son nom (un utilisateur anonyme est un refus).

### Ce qu'Escouade fait sur GitHub

- **Ouvrir une PR** : en brouillon si demandé ; `Closes #n` est ajouté à la description s'il manque. Relecteurs et étiquettes sont demandés ensuite : si GitHub les refuse, la PR reste ouverte.
- **Lire les PR** : état, approbations, changements demandés, fils ouverts, conflit, auto-merge et checks de la dernière révision ; toutes les PR demandées en une seule requête. Aussi les PR d'une branche.
- **Merger** (merge, squash, rebase) et **activer l'auto-merge** ; quand le dépôt ne l'autorise pas, l'erreur de GitHub est rendue telle quelle.
- **Checks** : check runs et statuts ; le journal d'un job de GitHub Actions ; « relancer ce qui a échoué » relance une exécution entière, pas un job.
- **Relectures** (le dernier mot de chacun), **commentaires** (fils de lignes avec leur état résolu, et la conversation), commenter, répondre, publier une relecture, et le dernier statut de chaque déploiement.
- **Économie du quota** : les lectures sont conditionnelles (une réponse inchangée ne compte pas dans la limite) ; les listes suivent les pages, 10 au plus. Sous 10 % du quota restant, Escouade étale ce qui reste de la fenêtre sur les appels restants ; à zéro, elle attend la remise à zéro, jamais plus de 30 s d'un coup. Les requêtes passent par le proxy des réglages (voir *Réglages*).

### Ce qu'Escouade fait sur GitLab
Sur gitlab.com et les instances auto-hébergées, par le plugin livré « GitLab » (voir *Les plugins livrés avec Escouade*). Le projet est nommé par son chemin entier, groupes et sous-groupes compris.
- **Ouvrir une MR** : en brouillon par le préfixe `Draft:` du titre ; `Closes #n` ajouté à la description s'il manque ; étiquettes ; relecteurs trouvés par leur identifiant (un relecteur inconnu est laissé de côté, la MR s'ouvre quand même).
- **Lire les MR**, une par une (une MR disparue est laissée de côté), celles d'une branche (la plus récente d'abord) et les 30 ouvertes du projet : état (ouverte, mergée, fermée), brouillon (le préfixe ôté du titre), conflit (rien n'est dit tant que GitLab vérifie, ni d'une MR mergée ou fermée), approbations, changements demandés, fils ouverts (lus seulement quand GitLab dit qu'il en reste), auto-merge, état du pipeline de tête, fork (son chemin, lu une fois). Les MR ouvertes du projet sont lues en un appel, sans approbations ni pipeline.
- **Merger** (merge ou squash ; le rebase et le fast-forward sont un réglage du projet, pas de l'appel : refusés avant tout envoi) et **merger quand le pipeline passe** (`auto_merge`, et `merge_when_pipeline_succeeds` des versions d'avant la 17.11, envoyés ensemble) ; GitLab qui n'active rien est une erreur.
- **Checks** : les jobs du pipeline de tête de la MR ; un job autorisé à échouer ne fait pas échouer (l'avertissement de GitLab) ; un job manuel facultatif est ignoré, un manuel bloquant en attente. Le journal d'un job par `/jobs/:id/trace` (dans le projet du pipeline). « Relancer ce qui a échoué » relance le pipeline (ses jobs en échec, en un appel).
- **Relectures** : les approbations, et ce que disent les relecteurs quand l'instance le donne (`/reviewers` : changements demandés, relu). **Commentaires** : les notes des discussions, sur une ligne du diff ou non, sans les notes système, avec leur état résolu. Commenter, répondre dans une discussion, la résoudre et la rouvrir, commenter une ligne, publier une relecture (le texte en note, chaque remarque en discussion sur ses lignes, puis l'approbation ; l'API n'a pas de « changements demandés ») et lire une MR entière : voir « GitLab lit et écrit une MR » plus bas.
- **Déploiements** de la branche : le dernier de chaque environnement parmi les 50 plus récents du projet (GitLab ne les filtre pas par branche), son état et l'adresse de l'environnement, sinon celle de son job.
- **Limites d'API** : les en-têtes `RateLimit-*` ralentissent les appels comme sur GitHub ; un 429 est attendu (`Retry-After`, 30 s au plus) puis la requête renvoyée une fois ; les listes suivent les pages (`Link`), 10 au plus. Chaque réponse dit à Escouade ce qui reste au compte.

### Ce qu'Escouade fait sur Gitea et Forgejo (Codeberg compris, ESC-58)
Le client est le plugin livré `dev.escouade.gitea`. Gitea et Forgejo partagent leur API pour ce dont Escouade a besoin ; le client lit la version de l'instance (`/api/v1/version`, une fois par compte ; celle de Forgejo porte `+gitea-<version>`) pour ce qui les distingue.
- **Ouvrir une PR** : un brouillon est un titre préfixé `WIP:` (ni l'un ni l'autre n'a de champ brouillon à écrire) ; `Closes #n` est ajouté à la description s'il manque ; les étiquettes sont données par leur identifiant (une étiquette inconnue est laissée de côté) ; les relecteurs sont demandés ensuite, et un refus ne reprend pas la PR.
- **Lire les PR** : état, brouillon, conflit (d'une PR ouverte), fork, approbations et changements demandés (le dernier mot de chacun ; un commentaire seul ne reprend pas une approbation, une relecture en attente ou écartée ne compte pas), fils ouverts (commentaires de relecture sans résolution) et état combiné des statuts de la dernière révision. Aussi les PR d'une branche, la plus récente d'abord. L'auto-merge déjà programmé n'est pas dit par l'API : il n'est pas affiché.
- **Merger** (merge, squash, rebase ; le rebase suivi d'un commit de merge existe aussi) et **auto-merge** (`merge_when_checks_succeed`) : l'instance ne le programme que sur une branche protégée ; le client lit la branche avant et, si elle ne l'est pas, refuse sans rien envoyer en disant laquelle. Une erreur de l'instance (contrôles non verts…) est rendue telle quelle.
- **Checks** : les statuts de la dernière révision (le plus récent de chaque contexte) ; ceux qu'Actions poste sont reliés à leur job par leur adresse, avec ses heures chez Gitea. Une CI tierce n'a qu'un statut et une adresse. Le **journal** d'un job se télécharge, et « relancer ce qui a échoué » relance chaque exécution en échec.
- **Relectures et fils** : le dernier mot de chacun, les commentaires de lignes avec leur état résolu et la conversation, commenter, publier une relecture avec ses lignes ; répondre dans un fil et le résoudre.
- **Capacités absentes, déclarées comme telles** : les **déploiements** n'existent ni chez Gitea ni chez Forgejo (aucune API) : la capacité est absente, rien n'est demandé. Ce qui dépend de la version est dit appel par appel (« Cet hébergeur ne sait pas faire »), jamais une erreur ni une réponse fausse, et l'interface n'affiche rien pour cela : le **journal** et les jobs des Actions (Gitea 1.25 et plus, Forgejo 12 et plus ; en dessous, des statuts sans job), la **relance** (Gitea 1.26 et plus ; aucune chez Forgejo), **répondre dans un fil et le résoudre** (Gitea 1.26 et plus ; aucun chez Forgejo). Ces versions viennent des sources et des notes de version, pas d'un essai.
- **Écarts relevés entre les deux** (d'après les swagger de Forgejo 16 et de la branche principale de Gitea) : le corps du merge (`do` / `Do`), les relecteurs à la création (Gitea seul), les exécutions et leurs jobs (`run_number`, `conclusion`, `{ jobs }` chez Gitea ; `index_in_repo`, un statut, une liste chez Forgejo).

### Ce qu'Escouade fait sur Azure DevOps

- **Ouvrir une PR** : brouillon, description coupée à 4 000 caractères, relecteurs trouvés par leur identité puis ajoutés un à un, étiquettes, et l'élément de travail d'un ticket venu d'Azure Boards fermé par la PR. Un relecteur ou une étiquette refusés ne reprennent pas la PR.
- **Lire les PR**, une par une (une PR disparue est laissée de côté), et celles d'une branche, la plus récente d'abord : état (active ; terminée = mergée ; abandonnée = fermée), brouillon, conflits, votes des personnes (pas des équipes : 10 et 5 approuvent, -5 et -10 demandent des changements), auto-complete, fork, fils ouverts sur des lignes.
- **Merger** et **auto-merge** (l'auto-complete, posé au nom du jeton) avec la stratégie demandée (merge sans fast-forward, squash, rebase, rebase puis merge). Une stratégie que la politique de la branche cible n'autorise pas est refusée avant tout envoi.
- **Checks** : les évaluations des politiques de build et de statut (celles des relecteurs, commentaires et éléments de travail sont la relecture), le dernier statut de la PR par contexte, puis les builds de la PR qu'aucune politique ne tient (le plus récent par pipeline). Journal : celui des tâches en échec du build (sinon de la dernière tâche). « Relancer ce qui a échoué » relance chaque build en échec.
- **Relectures** : les votes. **Commentaires** : ceux écrits dans les fils (pas les messages d'Azure : votes, pushes) ; un fil est résolu quand il est corrigé, fermé, « won't fix » ou « by design ». Commenter, répondre, résoudre un fil. Publier une relecture : un fil par commentaire de ligne, le texte, puis le vote du jeton (10, -5, aucun pour un simple commentaire).
- **Refus** : un 401, un 203 ou une page de connexion sont un jeton refusé. Une limite (429, ou 503 avec `Retry-After`) est attendue une fois, 30 s au plus, puis la requête renvoyée ; les en-têtes de limite ralentissent les appels comme sur GitHub.

## Réglages

Réglages › Services connectés › « Hébergeurs de code », une page d'Escouade (voir *Réglages*) :

- Chaque compte : hébergeur, hôte, état de sa dernière vérification (« Connecté » ; « Jeton expiré ou révoqué » sur un 401 ; « Droits manquants : … » quand l'hébergeur dit les droits du jeton ; « Injoignable »), « Jeton de gh », « Sert aussi à GitHub Issues » (ou à GitLab Issues ; sinon « Pas de tickets : PR et CI seulement »), les projets dont le dépôt est sur l'instance, « Déconnecter ». Les comptes sont vérifiés à l'ouverture de la page et par « Vérifier ».
- Les hôtes des dépôts des projets sans compte : « Aucun compte, pour le projet … » et « Connecter <hôte> », qui pré-remplit l'adresse (celle du dépôt en https, port compris ; celle de l'organisation sur Azure DevOps) et devine le type d'instance (GitLab, Gitea, Forgejo) en interrogeant sa version.
- « Connecter un hébergeur… » : hébergeur, adresse (son instance publique si vide), e-mail (Bitbucket), jeton (vide : celui de la CLI), les droits à lui donner, « Créer un jeton ».
- Les messages du cœur qui renvoient à un compte manquant (« Hébergeur inconnu pour <hôte> : connecte-le dans Réglages › Services connectés. ») nomment cette page ; ceux des plugins livrés disent encore « Réglages › Intégrations » jusqu'à leur prochaine version au store.

## Limites

- Bitbucket Cloud : rien n'a été essayé pour de vrai (écrit d'après la documentation de l'API, testé sur un faux serveur ; la liste des essais à faire est dans `docs/TODO-2.2.md`) ; pas d'auto-merge (l'API n'en a pas), pas d'étiquettes, pas de relance de jobs.
- Les droits d'un jeton ne sont lus que pour un jeton GitHub classique et sur GitLab ; un jeton GitHub à droits fins, Bitbucket, Gitea / Forgejo et Azure DevOps ne les disent pas.
- GitHub : les écritures (créer, merger, auto-merge, commenter) n'ont pas encore été essayées pour de vrai (voir `docs/TODO-1.8.md`).
- GitLab : écrit d'après sa documentation et ses sources, essayé sur des réponses enregistrées sur gitlab.com, jamais sur une vraie instance avec un jeton (décision du 2026-10-16 ; ce qui reste à essayer : `docs/TODO-2.2.md`). Les jobs d'un pipeline déclenché (`bridges`) et les statuts externes d'un commit ne sont pas des checks.
- Gitea / Forgejo : aucun essai réel (décidé le 2026-10-16) ; le client est écrit d'après les swagger des deux et testé sur un faux serveur nourri de réponses écrites d'après eux. Restent à essayer sur Codeberg et un Gitea, les routes des Actions d'abord (`docs/TODO-2.2.md`).
- Azure DevOps : pas de déploiements ; le jeton de `az` ne vaut que pour dev.azure.com ; un essai réel avec un jeton reste à faire (ouvrir une PR brouillon, la lire, commenter, répondre, résoudre, l'abandonner).

## Les comptes servis par un plugin (ESC-212)

- Le jeton d'une instance est aussi sous `plugin:<id>:account:<hôte>` ; `forge:<hôte>` reste tenu à côté pour une version d'avant (voir *Les comptes partagés par plugin*).
- Quand un plugin installé sert le même hébergeur, le formulaire demande « Servi par » ; ses PR, sa CI et sa source de tickets passent alors par ce plugin. « Sert aussi à … » suit les points du compte.

## Ce qu'Escouade fait sur Bitbucket Cloud (ESC-57)

Servi par le plugin livré `dev.escouade.bitbucket` ; compte : e-mail et jeton d'API Atlassian (les mots de passe d'application sont retirés).

- **Ouvrir une PR** : brouillon si demandé (le champ `draft`), `Closes #n` ajouté à la description s'il manque, relecteurs par identifiant de compte ou `{uuid}` ; si Bitbucket refuse un relecteur (un pseudo n'en est pas un), la PR s'ouvre sans eux. Pas d'étiquettes sur Bitbucket.
- **Lire les PR**, une par une (une PR disparue est laissée de côté), celles d'une branche (tous états) et les ouvertes d'un dépôt : état (fusionnée, refusée ou remplacée = fermée), brouillon, approbations et changements demandés (les participants), fils de lignes ouverts, fork. Les fils et les checks ne sont lus que pour une PR ouverte. Bitbucket ne dit pas d'avance si une PR a des conflits : « inconnu ».
- **Merger** (merge commit, squash, rebase fast-forward, rebase puis merge) ; un merge que Bitbucket fait en tâche de fond est attendu. **Pas d'auto-merge** : l'API n'en a pas, la capacité est déclarée absente ; Escouade attend la CI et merge elle-même, et le dit.
- **Checks** : les statuts de commit de la PR, un par clé (le dernier mot) ; un run de Bitbucket Pipelines a un journal, lu étape après étape sous le nom de l'étape (la fin de chacune, 256 Ko au plus). Une autre CI ne donne qu'un statut et une adresse. Pas de relance.
- **Relectures** (approuvé, changements demandés), **commentaires** (fils de lignes et leur état résolu, la conversation, les supprimés écartés), commenter, répondre, résoudre un fil, publier une relecture (commentaires de ligne, texte, puis approbation ou changements demandés), et les déploiements d'un commit par environnement.
- **Limite horaire** : 1000 appels par heure (plus pour un gros espace de travail) sans compteur dans les réponses : Escouade compte ses appels, croit `X-RateLimit-Limit`, prend `X-RateLimit-NearLimit` pour « un cinquième restant », étale ce qui reste de l'heure (30 s au plus d'un coup) ; un 429 est attendu (`Retry-After`) puis renvoyé une fois.

## Les environnements d'un dépôt (ESC-67)

Une opération de plus des hébergeurs, `environments` (`forge/environments` des plugins) : les déploiements récents du dépôt, toutes branches, le plus récent d'abord, et de chaque environnement au moins le dernier et le dernier réussi, avec leur commit, leur date, leur auteur, l'adresse de l'environnement et celle du job. Un hébergeur qui ne la sert pas répond « Cet hébergeur ne sait pas faire » (voir *Environnements et déploiements*).

- **GitHub** : `/deployments` (30), puis le dernier statut de chacun jusqu'au dernier succès de chaque environnement (12 statuts au plus) ; les environnements transitoires (aperçus) sont laissés de côté. Adresse : `environment_url` ; job : `log_url`, sinon `target_url`.
- **GitLab** : `/deployments` du projet (50, les plus récemment mis à jour d'abord) ; adresse : `external_url` de l'environnement ; job : son `deployable`.
- **Bitbucket Cloud** : les environnements, puis les déploiements (3 pages), rangés par leur date ; pas d'adresse d'environnement ni d'auteur ; job : l'exécution du pipeline.
- Une PR lue mergée dit aussi le commit de son merge (`mergeCommit` de GitHub, `squash_commit_sha` / `merge_commit_sha` / `sha` de GitLab, `merge_commit` de Bitbucket).
- Un déploiement lu dit aussi son commit, sa date, son auteur et son job, dans `deployments` comme dans `environments`.

## Les hébergeurs en WASM (ESC-345)

Les cinq hébergeurs ne sont plus des process `escouade-plugins <nom>` : chacun est un module WASM, dans l'hôte de l'app (voir *Tous les plugins en WASM*). Tout ce qui précède reste vrai, à ceci près :

- Le proxy et la vérification TLS sont ceux de l'hôte : un changement de Réglages › Réseau atteint l'appel suivant, sans relancer le plugin.
- Un journal de CI de plus de 8 Mio se dit trop long. En process, il se lisait.
- Sur une GitHub Enterprise Server dont le stockage des journaux est sur un autre hôte que l'instance, le journal d'un job ne se lit pas : le plugin dit le refus. Le reste marche.

## Statistiques d'usage

Quatre événements disent, si l'utilisateur a accepté les statistiques, que les hébergeurs servent. Rien de plus : ni dépôt, ni numéro, ni titre, ni adresse d'une instance.

- `pr_opened` : Escouade ouvre une PR (une par dépôt d'un projet à plusieurs dépôts). `from` : `agent` ou `ticket` ; `forge`.
- `pr_merged` : la PR d'un ticket est mergée, depuis Escouade ou chez l'hébergeur. `forge`. Une PR d'agent ordinaire n'est pas comptée : Escouade ne la merge pas.
- `ci_fix_started` : une CI en échec est donnée à un agent. `from` : `agent` ou `ticket` ; `by` : `user` ou `autopilot`. Un refus n'est pas compté.
- `pr_review_started` : une PR part en relecture chez un agent (voir *Relecture d'une PR par un agent*). `forge`. Ce qu'il en dit n'est pas envoyé.

`forge` vient d'une liste fermée : `github`, `gitlab`, `bitbucket`, `gitea` (Forgejo compris), `azure`, sinon `other` pour l'hébergeur d'un plugin d'un tiers, jamais nommé.

## Ce qui reste chez l'utilisateur

Rien ne part vers les serveurs d'Escouade : les jetons restent sur le poste (trousseau du système, sinon `integrations.json`), et les appels vont de l'app à l'hébergeur, par le proxy des réglages réseau. La page Confidentialité du site le dit, avec ce que voient l'hébergeur et le service du harness (une relecture et les textes proposés lui donnent le diff), et elle liste chaque événement : un test du site la compare à `src-tauri/src/telemetry.rs`.

Le site dit aussi ce qui a été essayé (page « Les hébergeurs de code ») : GitHub en lecture sur le vrai service ; ses écritures contre le faux GitHub des tests ; les autres d'après leur documentation, contre de faux serveurs. Une page ne promet pas plus que ce qui a tourné.

## Lire une PR entière (ESC-452)

Premier ticket des PR dans Escouade (2.3, direction A : `design/pr-2-3/README.md`). Rien ne se voit encore : le cœur sait lire une PR entière, que la vue de la PR (PR-2 et suivants) affichera.

- **Quatre lectures d'un hébergeur**, déclarées par ses capacités (`reading` : description, commits, fichiers, fils) : `forge/description` (le texte de la PR, ses étiquettes, son commit de tête et de base, quand elle a changé, ses comptes de lignes, de fichiers et de commits), `forge/commits` (du plus ancien : identifiant, message entier, auteur, date), `forge/files` (chemin, ancien chemin, ajouté / modifié / supprimé / renommé / copié, lignes ajoutées et retirées) et `forge/threads` (les fils sur des lignes : fichier, ligne, première ligne, ligne d'origine, côté du diff, état ouvert, résolu ou dépassé, le premier commentaire puis ses réponses, l'extrait du diff ; puis les commentaires de la conversation, sans fichier ni ligne).
- **GitHub les sert** (plugin `dev.escouade.github` 2.3.0, kit 0.1.5) : la PR en REST (lecture conditionnelle), ses commits et ses fichiers page après page, ses fils en GraphQL (100 fils, 100 commentaires chacun) et la conversation. Un fil résolu se dit résolu même s'il est dépassé. **Azure DevOps les sert aussi** (plugin `dev.escouade.azure-devops` 2.3.0, ESC-39 ; voir « Azure DevOps lit et écrit une PR » plus bas), **et GitLab** (plugin `dev.escouade.gitlab` 2.3.0, ESC-49 ; voir « GitLab lit et écrit une MR »). **Gitea / Forgejo et Bitbucket Cloud** déclarent qu'ils ne savent pas encore (PR-9) : leur plugin répond « Cet hébergeur ne sait pas faire », et la partie manque sans erreur.
- **Le diff vient de git**, pas de l'hébergeur : la tête et la base sont récupérées dans `refs/escouade/review/<n>/read/…`, supprimées aussitôt ; aucune branche ne bouge, rien n'est poussé. Chaque ligne a son numéro dans la base et dans la tête ; un fichier binaire le dit ; un fichier généré (verrou, minifié) est marqué ; au-delà de 3 000 lignes par fichier et 30 000 par PR, le fichier est coupé et le dit. Une PR d'un autre dépôt que celui du projet est lue sans lignes, avec la raison.
- **Gardée** : redonnée telle quelle pendant 20 s ; ensuite, deux appels (la PR et sa description) disent si elle a changé (son état, sa CI, ses relectures, ses fils ouverts, son commit de tête, sa date de mise à jour) ; sinon tout est relu. Le suivi des PR (la liste du projet, les PR des agents, celles des tickets) la marque à relire dès qu'il la voit changer, et le dit à la fenêtre. Une lecture qui échoue n'est pas gardée ; près de la limite d'appels de l'hébergeur, la dernière lecture reste.
- **Données d'un tiers** : titre, description, messages de commit, chemins, fils et noms sont écrits par quiconque peut ouvrir une PR. La lecture le dit (`thirdParty`), la fenêtre les montre comme du texte, et `get_pull_request` les donne dans sa balise de données d'un tiers, avec la description, les commits, les fichiers (sans lignes) et les fils et leur état, jamais comme une consigne. Rien n'est écrit chez l'hébergeur.

## Écrire sur une PR (ESC-474)

PR-4 des PR dans Escouade. Ce que la vue de la PR écrit chez l'hébergeur, sous le compte de l'utilisateur et à son clic seulement (voir *Pull requests*, « Les fils »). La lecture d'une PR entière (ci-dessus), elle, n'écrit rien.

- **Cinq écritures d'un hébergeur**, déclarées par ses capacités (`writing` : commenter la PR, commenter une ligne, répondre, résoudre, rouvrir) : `forge/comment` (un commentaire de la conversation), `forge/lineComment` (un commentaire sur une ligne ou une plage du diff, du côté de la tête ou de la base pour une ligne supprimée, sur le commit lu : un nouveau fil), `forge/reply` (une réponse sous le premier commentaire d'un fil), `forge/resolve` (un fil résolu, par son identifiant chez un hébergeur qui lit les fils) et `forge/unresolve` (un fil rouvert). La fenêtre ne montre que les boutons que l'hébergeur déclare, et dit ce qu'il ne sait pas faire.
- **GitHub les sert toutes** (plugin `dev.escouade.github` 2.3.0, kit 0.1.5) : les commentaires et réponses en REST, la résolution et la réouverture en GraphQL (`resolveReviewThread`, `unresolveReviewThread`). Un fil qu'il ne connaît plus (supprimé entre-temps) se dit en 404. **Azure DevOps les sert toutes aussi** (plugin 2.3.0, ESC-39), **et GitLab** (plugin 2.3.0, ESC-49). **Gitea / Forgejo et Bitbucket Cloud** déclarent commenter la PR, répondre et résoudre, ce que leur plugin faisait déjà, sans essai réel ici (PR-9) ; ni commenter une ligne seule ni rouvrir.
- **Au clic seulement** : le cœur n'écrit que par la commande `pr_write` de la fenêtre ; aucun outil du serveur MCP ne commente, ne répond ni ne résout, et un agent ne le demande jamais. Un texte vide ou de plus de 65 536 caractères, une ligne ou un fil manquant, une écriture que l'hébergeur ne déclare pas sont refusés avant de partir.
- **Les refus** se nomment pour la fenêtre : jeton refusé (401), jeton sans le droit d'écrire (403 qui n'est pas la limite), fil ou commentaire disparu (404), limite d'appels, hébergeur injoignable ; sinon les mots de l'hébergeur.
- **Écrit**, la lecture gardée de la PR est marquée à relire : la vue la relit aussitôt.

## Le contrôle d'une PR (ESC-488)

PR-8 des PR dans Escouade. Ce que la vue de la PR change chez l'hébergeur pour la mener à son merge, sous le compte de l'utilisateur et à son clic seulement (voir *Pull requests*, « Le contrôle de la PR et la boîte de merge »).

- **Une lecture et dix écritures d'un hébergeur**, déclarées par ses capacités (`writing` : `control`, `draft`, `reviewers`, `labels`, `updateMerge`, `updateRebase`, `rerunCheck`, `cancelAutoMerge`, `deleteBranch`), à côté de ses stratégies de merge et de son auto-merge, qui disent déjà `forge/merge` et `forge/autoMerge` : `forge/control` (où la PR en est pour son merge : propre, en retard sur sa cible, retenue par les règles de la branche protégée, en conflit, brouillon, contrôles en échec non requis, ou pas encore connu ; si une approbation est exigée ; ses étiquettes ; la méthode de son auto-merge ; si le dépôt supprime seul une branche mergée), `forge/candidates` (les personnes à qui demander une relecture et les étiquettes du dépôt, avec leur couleur), `forge/setDraft`, `forge/requestReviewers`, `forge/removeReviewer`, `forge/addLabels`, `forge/removeLabel`, `forge/updateBranch` (fusion de la cible ou rebase), `forge/rerunCheck` (un job seul), `forge/cancelAutoMerge` et `forge/deleteBranch`. La fenêtre ne montre que ce que l'hébergeur déclare, et dit le reste.
- **GitHub les sert toutes** (plugin `dev.escouade.github` 2.3.0, kit 0.1.5) : l'état pour le merge en GraphQL (`mergeStateStatus`, `reviewDecision`) et, pour le retard, la comparaison des deux têtes en REST (lecture conditionnelle) ; les personnes assignables et les étiquettes (100 au plus) en GraphQL ; brouillon et prête (`convertPullRequestToDraft`, `markPullRequestReadyForReview`), la mise à jour de la branche (`updatePullRequestBranch`, `MERGE` ou `REBASE`) et l'auto-merge éteint (`disablePullRequestAutoMerge`) en GraphQL ; les relecteurs, les étiquettes, la relance d'un job d'Actions (`/actions/jobs/<id>/rerun`) et la suppression d'une branche (`/git/refs/heads/<branche>`) en REST. Un refus de GraphQL dit son statut comme REST : `FORBIDDEN` 403, `NOT_FOUND` 404, `RATE_LIMITED` 429, le reste 422 avec les mots de GitHub. **GitLab, Gitea / Forgejo, Bitbucket Cloud et Azure DevOps** n'en déclarent aucune pour l'instant (PR-9) : leur boîte de merge garde leur merge et leur auto-merge.
- **Au clic seulement** : le cœur n'écrit que par les commandes `pr_write` et `pr_merge` de la fenêtre (`pr_control` et `pr_candidates` lisent) ; aucun outil du serveur MCP, aucun agent. Une personne, une étiquette ou un job vides, une opération que l'hébergeur ne déclare pas, une stratégie qu'il ne sert pas, une PR qui n'est plus ouverte sont refusés avant de partir.
- **Le merge depuis la vue** (`pr_merge`) : la méthode choisie par l'utilisateur, puis, pour la PR d'un ticket, ce qu'ESC-62 fait d'un merge (le ticket « Terminé », la cible récupérée) ; la branche supprimée chez l'hébergeur et le worktree de l'agent retiré seulement quand l'hébergeur dit la PR mergée, jamais la branche d'un fork. Une PR d'agent mergée ainsi n'est pas comptée dans `pr_merged`, réservé à celles des tickets.
- **Les refus** se nomment pour la fenêtre, en plus de ceux d'« Écrire sur une PR » : `conflict` (409, ou un hébergeur qui dit la PR non mergeable ou en conflit), `protected` (une approbation exigée, une règle de la branche protégée, une branche pas à jour) et `checkRequired` (un contrôle requis qui manque).
- **Les droits du jeton** : un jeton GitHub classic `repo` suffit ; un jeton à droits fins demande Pull requests et Contents en écriture, et Actions en écriture pour relancer un job (docs du plugin GitHub, « Permissions »).

## Ta relecture (ESC-494)

PR-7 des PR dans Escouade. La relecture de l'utilisateur, publiée en une fois sous son compte et à son clic seulement (voir *Pull requests*, « Ta relecture »).

- **Par l'opération de relecture** que les plugins d'hébergeur servaient déjà pour la relecture d'un agent (ESC-66) : `forge/review`, un `ReviewDraft` (son verdict, son texte, ses commentaires de lignes). Depuis la 2.3 (protocole 0.1.6, kit 0.1.5), chaque commentaire dit aussi sa plage (`startLine`) et son côté (`side`, la base pour une ligne supprimée), et la relecture le commit dont le diff a été lu (`commit`) ; un plugin qui les ignore publie comme avant.
- **Déclarée par ses capacités** (`writing` : `review`, la relecture qui commente ; `approve` et `requestChanges`, les verdicts) : un verdict que l'hébergeur ne déclare pas n'est pas offert, et le panneau dit pourquoi. GitHub les déclare toutes, avec les commentaires de lignes (le plugin 2.3.0 les met sur leur plage, leur côté et le commit lu, en un seul `POST /pulls/<n>/reviews`). Azure DevOps les déclare aussi, avec les commentaires de lignes (plugin 2.3.0, ESC-39 : son texte, puis chaque remarque sur ses lignes, puis le vote). GitLab déclare `review` et `approve` sans `requestChanges`, avec les commentaires de lignes (plugin 2.3.0, ESC-49 : son texte en note, puis chaque remarque en discussion sur ses lignes, puis l'approbation ; son API REST n'a pas de demande de changements). Gitea / Forgejo et Bitbucket Cloud déclarent les trois verdicts, que leur plugin savait déjà donner. Sans essai réel ailleurs qu'aux faux GitHub, Azure DevOps et GitLab (PR-9) ; tant qu'ils ne commentent pas une ligne depuis Escouade, le cœur met leurs remarques sur des lignes dans le texte de la relecture, chacune avec sa place (ESC-39).
- **Sur sa propre PR**, le cœur refuse tout autre verdict que « Commenter » avant de demander quoi que ce soit : son auteur est le compte avec lequel l'hébergeur est lu (`Core::pr_me`).
- **Les refus** : ceux d'« Écrire sur une PR », et `lines` pour un 422 d'une ligne que l'hébergeur n'a plus dans son diff (GitHub : `errors: ["Line could not be resolved"]`, que le kit lit maintenant dans la liste `errors`) ; le cœur relit alors le diff et dit dépassée la remarque qui a perdu sa ligne. Tout reste en attente.
- **Le parcours de parité** de GitHub compte `forge/review` parmi ses opérations changées depuis le portage (`SINCE_THE_PORT`, `tests/fixtures/plugins/parity/github-host-since.json`), et le test des écritures déclarées vérifie que chaque hébergeur sert la relecture qu'il déclare.

## Azure DevOps lit et écrit une PR (ESC-39)

Le plugin `dev.escouade.azure-devops` 2.3.0 (kit 0.1.5, API REST 7.1) sert la lecture d'une PR entière, les écritures des fils et la relecture comme GitHub. Le cœur le déclare (`reading` : toutes ; `writing` : `lineComment` et `reopen` en plus de commenter, répondre, résoudre et des trois verdicts).

- **La description** (`GET pullRequests/<n>`) : son texte en Markdown, ses étiquettes actives, le commit de sa tête et de sa base. Azure ne date pas une PR : sa dernière mise à jour est le dernier changement de ses fils.
- **Les commits** (`pullRequests/<n>/commits`) page après page par `x-ms-continuationtoken` (100 par page, 50 pages au plus), du plus ancien ; auteur selon git, lien sous le dépôt.
- **Les fichiers** : ceux de la dernière itération (`iterations`, puis `iterations/<n>/changes` page après page par `nextSkip`), comparée à la base : ajouté, modifié, supprimé, renommé (avec l'ancien chemin) ; les dossiers écartés. Les lignes restent celles de git.
- **Les fils** (`threads?$iteration=<dernière>&$baseIteration=0` : leurs lignes suivies jusqu'à la dernière itération) : fichier, dernière et première ligne, côté (`rightFile*` pour la tête, `leftFile*` pour une ligne supprimée), ligne d'origine, le premier commentaire puis ses réponses, et l'état : `active` et `pending` ouverts, `fixed`, `closed`, `wontFix` et `byDesign` résolus. Sont écartés les fils d'Azure (votes, poussées, relecteurs : `CodeReviewThreadType`, ou des commentaires système seuls), les fils et les commentaires supprimés. Un fil sans fichier est un commentaire de la conversation.
- **Commenter une ligne** : un fil avec `threadContext` (le fichier avec son `/`, la ligne ou la plage, de la tête ou de la base) et `pullRequestThreadContext` (la dernière itération, `firstComparingIteration` 1, et le `changeTrackingId` du fichier dans ses changements). Quand le commit lu par l'utilisateur n'est plus celui de la dernière itération, ou que le fichier n'est pas dans ses changements, rien n'est posé : un 422 le dit (« la ligne ne se place pas : la PR a changé depuis ta lecture (itération 3, tu as lu la 2). Relis-la »), comme GitHub dit une ligne qu'il ne résout pas.
- **Rouvrir un fil** : son statut `active` ; le résoudre, `fixed`. Il se nomme par son id, ou par un commentaire (`<fil>:<commentaire>`).
- **La relecture** (« Ta relecture », et celle d'un agent par ses commentaires) : Azure n'a pas d'objet relecture. Le texte part dans un fil de la conversation, puis chaque remarque dans un fil sur ses lignes (placées avant que rien ne parte : une ligne qui ne se place pas n'envoie rien), puis le vote (10 approuver, -5 en attente de l'auteur pour demander des changements, aucun pour commenter). Un appel qui échoue en route garde le statut d'Azure et dit ce qui est déjà parti (« Déjà parti sur la PR : le texte, `src/login.ts:12`. »).
- **Le parcours de parité** compte `forge/unresolve`, `forge/lineComment` et `forge/review` d'Azure parmi les opérations changées depuis le portage (`tests/fixtures/plugins/parity/azure-devops-host-since.json`). Le faux Azure DevOps des tests du plugin (`plugins/azure-devops/src/pulls_tests.rs`) répond comme l'API 7.1. L'essai réel sur une PR de l'utilisateur reste à faire (`real_azure_devops`, ignoré).

## GitLab lit et écrit une MR (ESC-49)

Le plugin `dev.escouade.gitlab` 2.3.0 (kit 0.1.5, API REST v4, sur gitlab.com et les instances auto-hébergées, à l'adresse que connaît déjà son compte) sert la lecture d'une MR entière, les écritures des fils et la relecture comme Azure DevOps. Le cœur le déclare (`reading` : toutes ; `writing` : `lineComment` et `reopen` en plus de commenter, répondre, résoudre, `review` et `approve`, sans `requestChanges`).

- **La description** (`GET merge_requests/:iid`) : son texte en Markdown, ses étiquettes, les commits de sa tête et de sa base (`diff_refs`), sa date de mise à jour et son nombre de fichiers (`changes_count`, tu quand GitLab dit « 1000+ »).
- **Les commits** (`merge_requests/:iid/commits`) page après page par `Link` (100 par page, 10 pages au plus), du plus ancien ; auteur selon git, lien vers sa page sur GitLab.
- **Les fichiers** : `merge_requests/:iid/diffs` page après page (GitLab 15.7 et après ; l'ancien `changes` d'une instance plus vieille) : ajouté, modifié, supprimé, renommé (avec l'ancien chemin), les lignes ajoutées et retirées comptées dans le diff. Les lignes restent celles de git.
- **Les fils** (`merge_requests/:iid/discussions`) : fichier et ligne de leur `position` (`new_line` pour la tête, `old_line` seule pour une ligne supprimée, la première ligne d'une plage par `line_range`), le premier commentaire puis ses réponses, et l'état (résolu quand ses notes qui peuvent l'être le sont toutes, `resolvable` et `resolved`). Les notes de GitLab (`system` : une poussée, une étiquette, une approbation) sont écartées, et une discussion qui n'a qu'elles. Une discussion sans `position` est un commentaire de la conversation.
- **Commenter une ligne** : une discussion avec une `position` de type `text` sur la dernière version de la MR (`versions`, puis `versions/:id` pour ses diffs) : ses trois commits (`base_sha`, `start_sha`, `head_sha`), les deux chemins du fichier, la ligne de son côté (`new_line` pour une ligne ajoutée, `old_line` pour une ligne supprimée, les deux pour une ligne inchangée, comme GitLab le demande, l'autre étant lue dans le diff) et, pour une plage, `line_range` avec le `line_code` de ses deux bouts. Quand le commit lu par l'utilisateur n'est plus la tête de la dernière version, ou que le fichier n'est pas dans ses changements, rien n'est posé : un 422 le dit (« la ligne ne se place pas : la MR a changé depuis ta lecture (version 3, tu as lu la 2). Relis-la »), comme GitHub dit une ligne qu'il ne résout pas.
- **Rouvrir un fil** : `PUT` de sa discussion avec `resolved` faux ; le résoudre, vrai. Il se nomme par son id, ou par une note (`<discussion>:<note>`).
- **La relecture** (« Ta relecture », et celle d'un agent par ses commentaires) : le texte en note de la MR, puis chaque remarque dans une discussion sur ses lignes (placées avant que rien ne parte : une ligne qui ne se place pas n'envoie rien), puis l'approbation (`approve`) si la relecture approuve. Une discussion par remarque plutôt que des `draft_notes` publiées ensemble (`bulk_publish`) : leur `position` n'est pas sûre sur une instance ancienne, et une remarque partie se dit. L'API REST de GitLab n'a pas de « demander des changements » (l'état d'un relecteur se règle dans son interface seulement ; issue gitlab-org/gitlab#451995) : une telle relecture publie son texte et ses remarques. Un appel qui échoue en route garde le statut de GitLab et dit ce qui est déjà parti (« Déjà parti sur la MR : le texte, `src/login.ts:3`. »).
- **Le parcours de parité** compte `forge/unresolve`, `forge/lineComment` et `forge/review` de GitLab parmi les opérations changées depuis le portage (`tests/fixtures/plugins/parity/gitlab-host-since.json`). Le faux GitLab des tests du plugin (`plugins/gitlab/src/whole_tests.rs`) répond comme l'API v4. L'essai réel sur une MR de l'utilisateur reste à faire.

## Un hébergeur sans commentaire de ligne (ESC-39)

Gitea / Forgejo et Bitbucket Cloud ne déclarent pas `lineComment` (PR-9). Leurs remarques sur des lignes partent quand même, sans rien promettre de plus :

- **« Publier les n remarques gardées »** de l'agent relecteur : la confirmation le dit avant le clic (« Gitea ne commente pas une ligne depuis Escouade : elles partent en un commentaire de la PR, avec leur fichier et leur ligne, sous ton compte, dans cet ordre : ») ; le cœur (`pr_review_send`) les publie en **un** commentaire de la PR, dans l'ordre, chacune après sa place (« `src/app.ts:12-14` : … », sa suggestion en bloc de code). Il part entier ou pas du tout : refusé, elles restent toutes à publier. « Publier » d'une seule remarque dit « Partira … dans la conversation de la PR ».
- **« Ta relecture »** : « + » sur une ligne offre « Ajouter à ma relecture » (pas « Commenter maintenant »), et la saisie le dit (« … ta remarque ira dans le texte de ta relecture, avec son fichier et sa ligne. ») ; le panneau aussi. À la publication, ses remarques vont dans le texte de la relecture, chacune après sa place, dans l'ordre, au lieu d'être refusées.

## Un hébergeur ou une source injoignable (ESC-536)

Un appel qui n'atteint pas son service (nom inconnu du DNS, connexion refusée, délai dépassé, réseau coupé) est une erreur à part. Elle vaut pour les plugins livrés Gitea / Forgejo, GitHub, GitLab, Bitbucket, Azure DevOps, Trello, Jira, Linear et ClickUp.

- **Son code** : `-32503`, celui d'un HTTP 503 (`-(32000 + statut)`). Le protocole ne change pas, il n'a pas de code à lui pour « injoignable » : c'est celui d'une passerelle qui ne joint pas son serveur. Le cœur la lit comme un `HttpError` 503, une panne passagère retentée plus tard (voir *Intégrations*). Le banc de conformité la compte comme typée. Avant, ces plugins rendaient `-32000`, une erreur que le banc refuse.
- **Son message**, dans la langue de l'interface : « Gitea injoignable : <cause>. Vérifie la connexion, l’adresse du compte ou le proxy (Réglages › Avancé › Réseau). » En anglais : « Gitea can’t be reached: <cause>. Check the connection, the account’s address or the proxy (Settings › Advanced › Network). » Pour Trello, Linear et ClickUp, dont l'adresse est fixe, le message ne parle pas de l'adresse du compte.
- **Sans compte** (aucun jeton gardé), `account/me` et les autres appels sont refusés tout de suite par un 401 (« aucun jeton pour … »). Rien ne part sur le réseau.
- **Le banc des plugins de la première main** (`node plugins/ci.mjs`) joue hors ligne, comme celui de la revue du store (`--offline`). Il ne dépend donc d'aucun service public : le 2026-11-18, codeberg.org, injoignable par le DNS du runner, avait fait échouer la CI de main. Chaque plugin teste lui-même l'hôte injoignable et l'absence de compte.

## Un nom dans une route de l'API (ESC-648)

Un nom mis dans une route de l'API d'un hébergeur (une branche, un dépôt, un ref, une étiquette) y est encodé segment par segment. Un segment `.` ou `..` reste pourtant un segment que le parseur d'adresses résout (la norme des URL lit aussi `%2e`, `.%2e`, `%2e.`, `%2e%2e` comme des points) : `forge/deleteBranch` avec la branche `../../../hooks/1` envoyait son `DELETE` sur `/repos/o/r/hooks/1`, et avec `../../..` sur le dépôt lui-même.

- Les plugins livrés GitHub, GitLab, Gitea / Forgejo, Bitbucket Cloud et Azure DevOps vérifient chaque adresse là où elle part (après la base jointe, avant toute requête) : **une route dont un segment est `.` ou `..`, sous l'une de ces formes, est refusée** en 400, rien n'est envoyé : « une route de l'API aurait changé par un nom à « . » ou « .. » (une branche, un dépôt) : rien n'est envoyé ». Le reste de l'adresse (sa requête, après `?`) n'est pas concerné ; un nom qui contient des points sans en être fait (`v1.2..rc`, `...`, `a...b`) passe.
- Git refuse déjà `..` dans un nom de branche, et la branche vient de l'hébergeur lui-même : c'est une défense, qu'aucun nom venu d'ailleurs ne contourne.
- Versions : GitHub 2.3.0 (pas encore publiée), GitLab 2.2.5, Gitea 2.2.4, Bitbucket 2.2.5, Azure DevOps 2.2.6. Le plugin GitHub de la 2.2 (main) garde le point tel quel dans ses routes, mais n'y met un ref qu'en lecture (`/commits/<ref>/check-runs`, `/status`) et n'a pas `forge/deleteBranch`.
