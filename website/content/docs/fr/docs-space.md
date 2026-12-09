# La spec et les décisions

La spec d’un projet et ses décisions sont des fichiers Markdown de son dépôt, que les agents lisent et tiennent à jour avec le code. Tu cherches une page ou une décision par Ctrl+K, et tu lis le pourquoi d’un changement dans « Ce qui change », sur le ticket.

## Les fichiers

Tout est sous `.escouade/`, dans le dépôt du projet, avec le code :

- `.escouade/spec/<sujet>/<page>.md` : les pages de la spec, rangées par sujet ;
- `.escouade/decisions/` : le registre des décisions, une par fichier, numérotées.

Ce sont des fichiers comme les autres : tu les lis et tu les modifies dans [l’éditeur](editor) ou ailleurs, et ils partent avec le commit du ticket qui les change. Il n’y a ni onglet, ni branche à part, ni bouton pour les partager : git s’en charge, comme pour le code.

Une page commence par un en-tête facultatif (`title`, `subject`, `tickets`…), puis son texte. Un fichier écrit à la main, sans en-tête, est une page quand même.

## Les agents tiennent la spec

Chaque agent d’un projet qui a au moins une page de spec reçoit une ligne, au démarrage : « La spec du produit est dans `.escouade/spec/` : lis la page du sujet, et mets-la à jour si ton ticket change ce que fait le produit. »

- L’agent lit et écrit les fichiers directement, ou par les outils du [serveur MCP](mcp) `get_spec_tree`, `read_spec_page`, `write_spec_page` et `search_spec`. Une page qu’écrit l’agent d’un ticket par `write_spec_page` reçoit la clé du ticket dans ses `tickets`.
- Ses changements de la spec sont dans la branche de son ticket, et se fusionnent avec son code.
- Aucune décision n’est demandée à un ticket. Rien ne bloque la validation : c’est à la relecture de voir si la spec a suivi.

## Le pourquoi d’un changement : « Ce qui change »

Un ticket « À tester » a un bouton « Ce qui change » sur sa carte du [Kanban](board), quand le [serveur MCP](mcp) est allumé ; la même vue s’ouvre sur sa ligne « Ticket à valider » de la [boîte « À toi »](inbox).

- **« Pourquoi »** : les réponses de « À toi » qui l’ont tranché (« Ton choix · « À toi » a-12 », la question, l’option choisie et le jour), puis ce que l’agent dit avoir fait (« Écrit par l’agent ») et ses critères, atteints ou pas.
- **« La spec, mise à jour avec le code »** : les pages de `.escouade/spec/` que le ticket change, avec leurs lignes ajoutées et retirées ; la première montre aussi ses premières lignes changées. Un clic sur une page ouvre son diff. Sinon : « Ce ticket ne change aucune page de la spec. »

Une demande de « À toi » qu’un agent marque comme une décision (`decision: true` de `ask_user`) reste attachée aux tickets qu’elle débloque : ta réponse revient dans leur « Ce qui change ».

## Chercher une page ou une décision : Ctrl+K

`Ctrl+K` (`⌘K` sous macOS) ouvre « Rechercher dans les conversations, la spec et les décisions » : la même palette que pour [les conversations](overview#rechercher-dans-les-conversations).

- Une page se trouve par son titre ou son texte ; une décision par son numéro (`5` ou `#5`), son titre ou son texte.
- Ce sont la spec et les décisions du projet affiché, quel que soit « Ce projet » ou « Tous les projets » (qui ne règle que les conversations). Elles viennent en tête, groupées « Spec » et « Décisions » ; un numéro seul suffit, dès un chiffre.
- Un résultat s’ouvre dans [l’éditeur](editor), à la phrase trouvée. Il faut donc l’éditeur allumé dans Réglages › Fonctionnalités ; sinon la palette le dit.

La recherche lit les fichiers du dossier du projet, sur ta machine : pas d’agent, pas de réseau.

## Les décisions

Le registre `.escouade/decisions/` reste lisible, avec ses numéros : une décision se cite par son numéro et se retrouve par Ctrl+K. Escouade n’en numérote plus de nouvelle à la validation d’un ticket. Un choix sur le produit se tranche dans « À toi », et se relit dans « Ce qui change » des tickets qu’il a débloqués.

## Depuis la 2.3

L’onglet Docs et ses espaces n’existent plus. Ce qu’ils faisaient se fait ailleurs :

| Avant | Maintenant |
|---|---|
| L’onglet Docs, la carte des sujets, l’arbre des pages | Les fichiers de `.escouade/spec/`, l’éditeur et Ctrl+K |
| Les discussions sur la spec | Un agent ordinaire, qui lit et écrit la spec |
| « Planifier » : de la spec aux tickets | Le chef d’escouade, ou `create_ticket` du serveur MCP |
| Les documents déposés | Les fichiers joints aux tickets, aux agents et à « À toi » |
| La branche des docs et « Synchroniser » | Le commit du ticket : la spec part avec le code |
| La comparaison au code, l’import d’une spec | La relecture du ticket |
| Une décision proposée à chaque ticket | Le pourquoi dans « Ce qui change » |

Rien n’est effacé : `.escouade/documents/` reste dans le dépôt, tel quel.

Au premier démarrage de la 2.3, Escouade recopie une fois, dans `.escouade/` du dossier du projet, la spec, les décisions et les documents qui étaient sur la branche des docs ou sur le serveur d’équipe. Elle ne commite rien et n’écrase aucun fichier : git te montre ce qui est arrivé, à toi de le commiter. Un fichier qui existe déjà avec un autre contenu reste là où il était.
