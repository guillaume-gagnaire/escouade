# Docs B5 : ce que le cœur ne sert plus, et la migration (ESC-848)

Docs B (direction B, choisie le 2026-12-09) remplace l'onglet Docs par trois choses : la spec que chaque agent lit et tient
(B4), la spec et les décisions dans Ctrl K (B3), et « Ce qui change » à la validation d'un ticket (B2). B1 a retiré l'onglet
de la fenêtre. B5 retire du cœur ce qui ne servait qu'à l'onglet, et migre une fois les docs vers `.escouade/`.

## Ce qui reste

- `.escouade/spec/` et `.escouade/decisions/` du dossier du projet restent la source : les agents les lisent et tiennent la
  spec (B4 : `follow_head`, `read_spec`, `search_spec`, `list_spec`, `write_spec`), Ctrl K y cherche (`search_spec_docs`,
  B3), « Ce qui change » nomme les pages touchées (B2, `spectouch`).
- La mémoire partagée (`.escouade/memory/`) et son choix pour une équipe (dépôt ou serveur d'équipe, `team_docs_status`,
  `team_docs_choose`) restent : c'est le carnet de travail des agents, pas les docs du produit.

## Ce qui part

- Les discussions (l'agent sans ticket qui discutait des docs), Planifier (la spec découpée en tickets), les Documents
  (`.escouade/documents/` lus, cherchés, ajoutés par l'app), l'import et la comparaison de docs, l'extraction de spec,
  Google Drive.
- La branche des docs : la synchronisation d'une branche fixe, son worktree, le partage des docs d'un ticket vers elle ou
  vers le serveur d'équipe (`docs_share*`, `docs_pull`), le versement de la spec, des décisions et des documents au serveur
  d'équipe. La spec part désormais avec le code, dans le commit du ticket.
- `Feature::Docs` : la fonctionnalité n'existe plus ; ses outils restants (la spec) sont toujours là.
- Les commandes de l'API à distance qui ne servaient qu'à cela (`discussion_*`, `docs_*`, `team_docs_settle`,
  `team_docs_dismiss`, `team_docs_remove_repo_files`).

Les fichiers ne sont jamais effacés : ni ceux de `.escouade/` (documents compris), ni la branche des docs, ni son worktree,
ni la copie de l'équipe.

## La migration, une fois

Au démarrage du cœur, chaque projet qui n'a pas encore de journal (`docs-migration.json` dans le dossier du projet des
données d'Escouade) est migré (`docsmigrate.rs`) :

1. **La source** : la copie du serveur d'équipe (`team-docs/.escouade/`) quand l'équipe gardait ses docs sur le serveur ;
   sinon la branche fixe des docs (`docs_branch`) : le dossier où git l'a extraite (le worktree d'Escouade ou un autre),
   sinon son dernier commit, local ou de suivi distant, lu par git sans `fetch`. Sinon rien.
2. **La cible** : `.escouade/spec/`, `decisions/` et `documents/` du dossier du projet, sur la branche extraite, sans commit :
   git les montre, l'utilisateur commite.
3. **Rien n'est effacé** : un fichier n'est écrit que si le projet n'en a pas. Le même est compté (`same`) ; un autre au
   même chemin, un lien, un chemin qui sortirait de `.escouade/` ou qu'un système refuse (`con.md`), un fichier illisible
   ou impossible à écrire reste où il était, nommé dans `left` avec la raison. La source n'est jamais touchée, ni les
   brouillons qu'un agent de ticket avait écrits pour la branche ou l'équipe (`ticket-docs/<clé>/work`), nommés eux aussi.
4. **Une fois** : le journal est la marque ; un projet sans rien à migrer en reçoit un aussi (`source: none`).
5. **Sans réseau** : seul git local est lu.

Essais : `docsmigrate_tests.rs` (un dépôt avec une branche des docs extraite, un dépôt où elle n'est qu'un commit, la copie
de l'équipe, rien à migrer, un chemin refusé).

## Les outils MCP retirés

`list_decisions`, `read_decision`, `propose_decision`, `replace_decision`, `list_documents`, `read_document`,
`search_documents`, `add_document`, `get_docs_to_share` et `share_docs` ne sont plus dans la
liste du serveur. Un client qui en appelle un quand même (une liste gardée, une habitude, un prompt écrit avant) reçoit un
**résultat d'erreur de l'outil**, pas une erreur de protocole : le texte nomme l'outil, dit pourquoi et quoi faire à la place
(`.escouade/spec/`, `search_spec`, « À toi »), en français ou en anglais (`mcp/retired.rs`). La passerelle HTTP les laisse
passer jusqu'au routeur (`Host::answers`) au lieu de les refuser comme inconnus. L'appel est noté refusé dans l'activité.

Pourquoi une erreur plutôt qu'un outil silencieux : un agent qui croit avoir proposé une décision ou partagé des docs
alors que rien ne se passe tromperait l'utilisateur ; une erreur claire lui fait changer de chemin.

## Rétrocompatibilité

- **`.escouade.yml`** : `parts.docs` est lu sans erreur ni avertissement et laissé dans le fichier (clé retirée). Le
  schéma publié ne le propose plus.
- **Réglages** (`settings.json`, `state.json`) : `features.docs`, `parts.docs` d'un projet, `docsBranch`, les vues et
  découvertes `docs`/`decision`, les faits `docs.filed`, `docs.gaps`, `decision.proposed` et `decision.accepted` se lisent
  toujours ; ils ne font plus rien. La politique d'entreprise garde la clé `features.docs` (« retirée »).
- **Le protocole de l'API à distance** passe à 2 (`PROTOCOL`), le plus ancien client admis reste 1
  (`MIN_CLIENT_PROTOCOL`) : l'app mobile, la PWA et le mode voiture n'utilisent aucune commande retirée ; une fenêtre
  d'avant qui en appelle une reçoit `unknown-command`. La forme du protocole est régénérée (`protocol-shape.txt`).
- **Le serveur d'équipe** n'est pas changé : il garde les docs que des postes d'avant y ont versées et sert la mémoire
  partagée comme avant. Une équipe aux versions mélangées : un poste d'avant peut encore y verser la spec ; un poste à jour
  n'en lit plus et garde la spec dans le dépôt.
