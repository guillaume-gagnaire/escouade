# La spec lue et tenue par les agents, sans décision par ticket (ESC-844, B4)

Direction B de l'étude Docs (« Fondu dans le travail », `design/docs-etude-2-3/PROPOSITIONS.md`), choisie le
2026-12-09. Ce document dit ce que fait B4 et justifie le choix laissé à son ticket : les outils de la spec, ou la
lecture directe des fichiers.

## Ce qui change

- **La consigne tient en une ligne**, donnée à chaque agent d'un projet qui a une spec, quel que soit son harness
  (`docsimport::follow_head`, par `Space::follow_rule`) :

  > La spec du produit est dans `.escouade/spec/` : lis la page du sujet, et mets-la à jour si ton ticket change ce
  > que fait le produit.

  Elle ne nomme aucun outil et ne demande aucune décision. Les fichiers d'une spec importée suivent, comme avant
  (« Ancienne spec, importée… »).
- **Plus de règle de spec dans le protocole d'un ticket** : `board::spec_rule` est retiré. La ligne arrive une fois,
  avec tous les agents, et non deux fois pour celui d'un ticket.
- **Plus de décision à la validation** : la validation d'un ticket n'accepte ni ne numérote plus les décisions que son
  agent a laissées (`docs_accept_ticket_decisions` est retiré). Une décision encore proposée par un agent reste
  proposée, sans numéro, et part avec le ticket telle qu'il l'a écrite. Le registre `.escouade/decisions/` ne change
  pas : ses fichiers et leurs numéros restent, en archive lisible. Accepter une décision à la main, dans la fenêtre,
  marche encore, jusqu'à B5.
- **Les agents déjà créés** gardent leurs consignes (`AgentMeta::append_prompt`, redonnées à chaque démarrage). À
  chaque démarrage, `told::brought_up` remplace l'ancienne tête (« La spec et les décisions de ce projet sont dans
  Escouade… ») par la ligne, et retire l'ancienne règle du ticket, qui demandait `propose_decision`.

## Les outils de la spec : option (a), gardés hors de `Feature::Docs`

`get_spec_tree`, `read_spec_page`, `write_spec_page` et `search_spec` ne sont plus des outils de la fonctionnalité Docs
(`features::TOOLS`), ni donc de la partie Docs d'un projet (`parts::of_tool`). Ils sont servis à tout agent, que Docs
soit coupé dans l'app (`features.docs = false`, le cas de l'utilisateur depuis le 2026-11-28) ou dans le projet. La
ligne ne les nomme pas : un agent peut aussi lire et écrire les fichiers de `.escouade/spec/` directement, comme
n'importe quel fichier du dépôt.

Pourquoi (a) plutôt que (b), les retirer :

1. **Les deux marchent avec (a).** La ligne vise le dossier ; un agent qui préfère les fichiers les lit dans son
   worktree, un agent qui préfère les outils les a. (b) retirerait un chemin qui marche sans rien gagner à la place.
2. **L'en-tête des pages.** Une page porte un en-tête (`title`, `subject`, `sources`, `tickets`, `decisions`,
   `compared`) que `write_spec_page` garde tel quel et complète (la clé du ticket dans `tickets`). Un agent qui
   réécrit le fichier à la main peut l'abîmer ; l'outil le protège.
3. **Où la spec vit.** Tant que B5 n'a pas retiré la branche fixe des docs et les docs d'équipe, la spec d'un tel
   projet n'est pas dans le worktree du ticket : les outils écrivent au bon endroit (la copie du ticket, versée à sa
   validation), la lecture directe non. Garder les outils évite de casser ces projets avant leur migration.
4. **La recherche.** `search_spec` rend les pages qui ont tous les mots, les meilleures d'abord, avec leur titre et
   les lignes trouvées : plus direct qu'un `grep` sur des pages longues.
5. **Le moins de changement.** Déplacer quatre noms hors d'une liste suffit, sans toucher au serveur MCP, aux
   clients ni aux tests de la clôture des projets privés, que les outils gardent.

Les outils des décisions (`list_decisions`, `read_decision`, `propose_decision`, `replace_decision`) restent dans
`Feature::Docs` et sortent de la consigne : plus rien ne les demande. Leur retrait du cœur est pour B5.

## La rétrocompatibilité

- Les fichiers de `.escouade/spec/` et de `.escouade/decisions/` ne changent pas de forme : rien de ce ticket ne les
  écrit autrement.
- Un `.escouade.yml` qui porte encore `spec_rule` (en tête ou dans `board`) ou un groupe `docs` se lit sans erreur ni
  avertissement : ces clés sont retirées (`projectfile::RETIRED`), ignorées, et ne sont pas réécrites.
- `parts.docs` se lit toujours : il ne dit plus rien de la spec, seulement des documents et du reste des Docs.
- Une Escouade d'avant, sur le même dépôt, lit les mêmes fichiers.

## Ce qui n'est pas ici

B1 (l'onglet), B2 (« Ce qui change » dans le ticket), B3 (Ctrl K), B5 (le cœur des discussions, de Planifier, des
Documents et de la branche des docs, avec les outils des décisions), B6 (le site, la spec et le CHANGELOG).
