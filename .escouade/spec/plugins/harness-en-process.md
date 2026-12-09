---
title: "Le contrat des harness en process"
subject: "plugins"
sources: ["docs/PLUGINS-DESIGN.md §4.5 et §4.6","docs/PLUGINS-DESIGN.md §8.29 (ESC-352)","docs/PLUGINS-DESIGN.md §8.34 (ESC-359)","docs/PLUGINS.md §2.2 et §8","docs/TODO-2.2.md (INT-9)","crates/escouade-plugin-protocol/src/engine.rs","crates/escouade-acp/src/terminal.rs","src-tauri/src/plugins/harness.rs","src-tauri/src/plugins/shared.rs","src-tauri/src/plugins/view.rs","src-tauri/src/tui.rs","Revue de dev.escouade.copilot-cli@2.2.5 (~/.escouade-review)","Revue de dev.escouade.antigravity-cli@2.2.7 (~/.escouade-review)","Essai de cmd sous Windows 11, ESC-430 (2026-11-12)","crates/escouade-plugins/src/runtime.rs","Capture de l'utilisateur, conversation d'un agent Claude Code (ESC-562, 2026-11-20)"]
tickets: ["ESC-221","ESC-223","ESC-225","ESC-224","ESC-283","ESC-226","ESC-352","ESC-362","ESC-359","ESC-430","ESC-433","ESC-470","ESC-562","ESC-590","ESC-623"]
decisions: [34,68,101,146,291,298,303]
compared: null
---

# Le contrat des harness en process

Le harness d'un plugin (`contributes.harnesses`) est servi par le process du plugin, comme tout plugin, de première main ou tiers. Il n'y en a encore aucun dans une release : le premier est le harness « Minimal » du plugin de démonstration, dans les builds de développement et les tests. Les harness d'aujourd'hui y passent un par un (INT-10).

## Ce qui reste au cœur

- **Le lancement.** Le plugin décrit le lancement (arguments, variables, fichiers, premières lignes) et ne lance rien. Le cœur lance le programme qu'il a trouvé lui-même, dans son Job object, sous WSL au besoin. Le harness survit à un plantage de son plugin.
- **Ce que le cœur vérifie avant de lancer**, quel que soit le plugin, sinon l'agent ne démarre pas et la raison est dite :
  - le jeton du serveur d'Escouade n'est jamais dans les arguments (« … met le jeton d'Escouade dans les arguments de son harness… ») ;
  - pour un projet privé, la clôture est appliquée et chaque chemin refusé figure dans le lancement (« … n'applique pas la clôture des projets privés… ») ;
  - un agent en lecture seule (l'Overseer) est tenu en lecture seule (« … ne tient pas son harness en lecture seule : la discussion ne démarre pas. », un message d'avant le retrait des discussions) ;
  - les fichiers ne sont écrits que dans le dossier de l'agent.
- **L'état de l'agent.** Le plugin traduit ce que dit le harness en éléments (texte, raisonnement, outil, demande, question, fin de tour, note), et le cœur les applique à la conversation. Ce que le plugin écrit au harness passe par le cœur.
- **Le terminal.** Les octets du PTY et les frappes ne passent jamais par le plugin : il décrit le lancement de la vue et lit ses hooks, et il met la réponse du cœur dans la forme de son harness.
- **Ce qui est déclaré** se lit sans lancer le plugin : le nom, le programme, les versions, les capacités (lecture seule, comptes par clé), les modèles, le dossier où le harness garde la mémoire d'un projet (proposée une fois à la mémoire partagée).

## Un plugin qui plante

- En plein tour : le plugin redémarre (trois fois en cinq minutes au plus) et le cœur lui redonne l'agent et ce qu'il n'avait pas traduit. Rien n'est montré deux fois. La conversation dit « Le plugin de <harness> a redémarré. ». Un outil en cours au moment du plantage est fermé à la fin du tour.
- Après le dernier plantage permis, l'agent s'arrête et la conversation dit « Le plugin de <harness> s'est arrêté après N plantages : l'agent s'arrête, sa session est gardée. Relance le plugin dans Réglages › Plugins, puis envoie un message. ».

## Les seuils

Mesuré sur le harness « Minimal », contre les chiffres d'INT-0 : au plus 5 ms de plus par ligne au rythme réel (0,66 ms au 99e centile), au moins 2 200 lignes par seconde (41 119), au plus 30 Mo par process de plugin (14 Mo). Chaque harness qui passe en process refait ces mesures.

## Un harness partagé par des agents

Un harness peut servir plusieurs agents d'un seul process (`opencode serve`, voir *OpenCode en plugin*). Le contrat le dit pour tous (`Launch::shared`) :

- **Le lancement reste au cœur.** Le plugin décrit le process et le marque partagé ; le cœur le lance une fois pour les agents du même plugin, du même programme et des mêmes variables, avec un agent par dossier si le plugin le demande, et l'arrête avec son dernier agent. Il survit donc au plantage de son plugin, comme tout harness.
- **Ce que le plugin lit seul**, le cœur ne le voit pas passer : les éléments arrivent sans être demandés (`agent/items`), dans leur ordre. Ce qu'un tel harness ne dit pas sur une ligne, la clôture et la lecture seule comprises, le plugin le tient ; seul un plugin livré avec l'app est cru sur la clôture.
- **Un plantage ou un arrêt se voit sans appel en cours** : chaque agent regarde l'état de son plugin. Les messages sont les mêmes que plus haut ; coupé pendant qu'un agent tourne, l'agent s'arrête en le disant, sa session gardée.

Une fin de tour et une question alertent comme pour les autres harness, quel que soit le plugin : c'est le cœur qui applique les éléments.

## Ce qu'un harness peut déclarer de plus

Depuis Copilot CLI (INT-10.3), pour tout harness, dans son manifeste :

- **`framing: "contentLength"`** : le cœur lit et écrit ses messages avec des en-têtes `Content-Length`, pas par lignes.
- **`closeLine`** : une ligne écrite juste avant de fermer son entrée (ce qui lui fait sauver sa session).
- **`opens`** : son plugin ouvre la session par le protocole du harness. L'agent est prêt quand le plugin le dit, avec les modèles du compte pour le menu ; le plugin peut aussi arrêter le harness en disant pourquoi, et cette raison finit l'agent.

Un plugin peut aussi faire demander au harness son quota, commander un titre ou une compaction par l'entrée du harness, écrire une carte entière (permission ou question, avec la portée de « Toujours », un formulaire) et dire le quota. Ce sont de nouveaux éléments : un plugin écrit avant reste tel quel.

Le fichier privé du serveur d'Escouade, quand le moteur en fait un, est donné au lancement : le jeton reste hors des arguments, et le cœur le vérifie toujours.
## Ce que Codex a ajouté au contrat (INT-10.4)

Codex se sert de ce qu'OpenCode et Copilot CLI y ont mis (voir plus haut), et y ajoute, pour tous :

- une compaction demandée au harness peut se poursuivre en un tour de celui-ci, qui la finit ;
- un plugin peut dire la dernière entrée d'où une copie repart quand aucun tour ne la porte, ce que fait l'agent quand l'élément suivant ne le dit pas, et la durée d'un tour selon le harness ;
- l'ouverture d'une session par le plugin a une limite de trois minutes : au-delà, l'agent le dit au lieu de rester bloqué ;
- **la clôture d'un projet privé** se compare au lancement quelle que soit la forme des barres d'un chemin Windows : Codex lit `C:/code/secret`, pas `C:\code\secret`.

## Ce qu'Antigravity CLI a ajouté au contrat (INT-10.8)

Un agent d'`agy` a plusieurs programmes à la suite : il ne prend son modèle, son effort et son mode qu'au lancement, et n'a pas de message qui arrête un tour. Un harness peut le déclarer (`relaunches`), et pour tous :

- **un plugin peut demander une relance** : le cœur arrête le programme et en démarre un autre depuis une nouvelle description, **vérifiée comme la première** (jeton, clôture, lecture seule, fichiers) ; ce qui s'écrit ensuite va au nouveau. Il peut aussi arrêter le programme et garder l'agent, jusqu'à la relance suivante ;
- **un programme qui finit de lui-même est dit au plugin**, derrière ce qu'il a écrit : le plugin en relance un autre, dit pourquoi l'agent s'arrête, ou laisse l'agent finir ;
- **un fichier s'écrit pendant que l'agent tourne**, dans son dossier seul et avec le même contrôle qu'au lancement (des règles lues à chaud) ;
- **toute réponse peut porter des éléments**, appliqués dans leur ordre : un message qui relance est une relance, puis une ligne écrite ;
- le manifeste peut écarter des lignes de la sortie d'erreur du harness : ses journaux nomment le compte ;
- un plugin qui redémarre retrouve le dossier de l'agent, ses dossiers lus, sa clôture, sa lecture seule et ses consignes, pour tout harness ;
- **la clôture d'un projet privé** se lit aussi dans un fichier JSON, où les barres d'un chemin Windows sont doublées, quelle que soit la barre finale.

## Ce que Claude Code a ajouté au contrat (INT-10.5)

Pour tous :

- **une réponse du harness attendue** : un appel peut dire ce qu'il écrit au harness et sous quel nom la réponse reviendra ; le cœur attend cette réponse sans retenir les appels suivants. C'est ce qui garde les erreurs d'un changement de modèle, d'effort ou de mode, d'une interruption et d'un titre ;
- **les tâches de fond et le lien au site de l'éditeur** ont leurs appels (arrêter une tâche, lire sa sortie, lier la session) ; un plugin qui ne les a pas reste refusé ;
- **la clôture d'un projet privé par un fichier** : le cœur écrit le fichier de réglages, et un lancement qui le nomme tient la clôture sans en épeler les chemins. Cela ne vaut que pour le fichier que le cœur a écrit lui-même ;
- une carte peut porter ses règles de « Toujours », son titre et son défaut à non, et rendre ces règles dans la réponse ;
- la fin d'un tour peut être comptée par le harness, modèle par modèle ; l'interruption reste décidée par le cœur ;
- un agent attend la fin de son lancement avant son premier appel : un message envoyé tout de suite n'est plus perdu ;
- **un plugin relancé sans plantage** (la langue ou le réseau changés relancent les plugins livrés) retrouve l'agent avant son prochain appel : une réponse à une carte n'est plus perdue ; coupé pendant un tour, l'agent s'arrête en le disant, sa session gardée ;
- chaque carte et chaque fin de tour d'un lot s'applique à part : aucune notification ni fin de tour n'en remplace une autre ;
- une ligne qui n'est pas du protocole, ou qui n'est pas de l'UTF-8, est gardée pour ce que dit la fin du harness ; les 30 dernières comptent.

## La vue terminal passe par le module (ESC-352)

Le cœur ne lie plus aucune crate de plugin : `src-tauri/Cargo.toml` ne dépend d'aucun dossier de `plugins/`. Une correction publiée au store corrige donc aussi la vue, sans attendre une version de l'app.

- **Le partage.** Le cœur garde le PTY, le fichier que l'interface du harness écrit (transcript, rollout, journal), ses hooks et l'état de l'agent. Le plugin dit ce que les lignes veulent dire, par `view/translate` : le cœur lui passe une ligne à la fois avec ce qu'il sait de l'agent (dossier, mode, modèle, session, tour en cours, interruption), le plugin rend des éléments, ceux d'`agent/frames` et ceux d'une vue (le message tapé, l'attente de l'utilisateur, la fin de tour, une ligne d'outil sans résultat, le lien à claude.ai).
- **Ce que seul le cœur sait** part comme une note, une ligne `{"escouade": …}` : la fin d'un tour, avec le coût que le cœur calcule pour Claude Code ; un hook qui dit ce que le fichier tait (Gemini CLI n'a que ses hooks).
- **Une instance à part.** Les vues d'un plugin tournent dans une instance du même module, à côté de celle de ses agents, sur un fil à elle et sans `escouade.call` : une vue ne demande rien à la machine. Le cœur attend sa réponse, par le même tour que le reste, dans le temps d'un tour du plugin.
- **Une instance en faute** est remplacée à l'appel suivant : les vues repartent de zéro, le cœur leur disant ce que la conversation contient déjà, et rien n'est montré deux fois. Un plugin arrêté ou changé perd son instance de vues.
- **Plugin coupé ou absent.** Le terminal marche encore, mais la conversation ne le suit plus, et elle le dit une fois : « Le plugin de <harness> n'a pas lu ce que sa vue a écrit (…). ». Avant, la vue marchait plugin coupé, sa traduction étant liée au cœur.
- **Le lancement de l'interface** passe aussi par le plugin depuis ESC-359 (plus bas) : le cœur ne garde plus de copie de ses mots.

- **Un module qui ne répond plus** n'est pas rappelé à chaque ligne, le cœur lisant sous le verrou de l'agent : le problème dit, les lignes passent sans lui 30 s, puis un seul essai, et ainsi de suite. Ces lignes ne sont pas relues. Un tour en cours se ferme quand même, sans son plugin.

## La clôture et la lecture seule après un redémarrage (ESC-362)

Un plugin redémarre sans que son harness s'arrête. Ce qu'il tient lui-même de la clôture et de la lecture seule, il le reprend de `agent/attach`, à la création de l'agent comme quand il lui est redonné, et ce que dit le cœur l'emporte sur ce qu'il avait gardé : une clôture retirée se retire.

- **Copilot CLI, Cursor, Gemini, Mistral Vibe et les harness ACP** tiennent la clôture dans le plugin, qui refuse d'après elle.
- **Codex** la redit à chaque tour (`turn/start`, son profil de clôture ou sa lecture seule).
- **OpenCode** la tient par les règles de sa session, et **Antigravity CLI** par ses règles : leurs plugins la reprenaient déjà.
- **Claude Code** n'a rien à reprendre : son process garde ses arguments et le fichier de réglages du cœur.

## L'interface lancée par son plugin, un compte lu par son plugin (ESC-359)

Le cœur ne garde plus de copie des mots des plugins de harness : il lance l'interface d'une « Vue X » et lit ce que dit un compte sur la description du plugin. Une règle de lancement corrigée au store corrige donc aussi l'interface, sans version de l'app.

- **`terminal/launch`.** Chaque plugin de harness décrit le lancement de son interface : Claude Code, Codex, Copilot CLI et Antigravity CLI dans leurs plugins ; Cursor CLI, Mistral Vibe et Gemini CLI par leur client ACP commun. Le cœur lui dit l'agent (modèle, effort, mode, consignes, session à reprendre, à nommer ou à copier, dossiers lus, serveur d'Escouade, clôture, lecture seule, hooks, noms des variables de son compte, jamais leurs valeurs) et vérifie la description comme celle d'un agent : jeton hors des arguments, clôture d'un projet privé, lecture seule d'une discussion, variables d'un tiers.
- **Les fichiers d'une interface** s'écrivent dans le dossier de l'agent, ou à côté de son fichier privé sous un nom qui commence par le sien ; le cœur les retire à la suppression de l'agent. Ce que le cœur écrit pour les agents d'un harness (la confiance et la clôture de Vibe, les réglages et les règles de Gemini, les hooks d'avant d'Antigravity retirés), il l'écrit d'abord pour son interface. La clôture de Claude Code et le refus du serveur d'Escouade restent le fichier de réglages du cœur.
- **Ce qui se lit avant que l'interface parte** passe par un process du compte : la confiance des hooks de Codex, les modèles que liste un compte de Copilot CLI (un modèle qu'il n'a pas part en « auto »), la copie d'une session de Copilot CLI. Une lecture qui échoue est dite dans la conversation quand elle empêche de suivre l'interface.
- **OpenCode** n'a pas de lancement à lui : son interface rejoint le serveur de l'agent.
- **Plugin coupé ou désinstallé** : l'interface ne s'ouvre pas, et la fenêtre dit pourquoi et que la vue Plugins le rallume ou l'installe. Une vue déjà ouverte garde son terminal ; la conversation dit qu'elle ne la suit plus (ESC-352).

### Un compte, par un process à lui

Les modèles et le quota d'un compte dont aucun agent ne tourne passent par son plugin (`account/read`) : le plugin décrit le process et ce qu'il lui écrit, le cœur le lance comme un agent (le programme qu'il a trouvé, les variables du compte, son Job object, une minute au plus) et lui passe ce qu'il répond, jusqu'à la réponse. Claude Code, Codex, Copilot CLI, OpenCode et Antigravity CLI y passent ; le texte rédigé d'Antigravity CLI aussi, dans un dossier que le cœur fait pour lui et retire.

**Restent au cœur, et pourquoi** : la connexion d'un compte de Codex (les comptes sont au cœur) ; le menu des modèles de Cursor CLI, Mistral Vibe et Gemini CLI, que le cœur fait aussi pour leurs agents qui tournent, à partir de ce que dit leur client ACP, et qui passera par le plugin quand ce client rendra ce menu lui-même ; la grille de prix d'OpenAI, avec celle d'Anthropic, le coût d'un tour restant calculé par le cœur ; les textes rédigés de Claude Code, Codex, Copilot CLI et OpenCode.

## Ce qu'une interface ne laisse pas passer (ESC-430)

Trouvé à la relecture de Copilot CLI 2.2.5 et d'Antigravity CLI 2.2.7 ; le cœur d'avant ESC-359 avait les mêmes défauts, corrigés aussi dans la 2.2.

- **`escouade-hook` par son chemin entier.** Les hooks d'une interface appellent `escouade-hook` par son chemin, jamais par son nom seul : sous Windows, `cmd` cherche d'abord un programme nommé seul dans son dossier courant, et un `escouade-hook.cmd` posé là (par un dépôt cloné, par une écriture acceptée) s'exécuterait à chaque hook. Sous Windows, le chemin est écrit avec des `/` et sans guillemets, que `cmd`, PowerShell et Git Bash lancent tels quels, et qu'`agy` (Go) ne réécrit pas en `\"`, que `cmd` ne lit pas. Un chemin qu'une ligne ne tient pas sans guillemets (un espace, un accent, un signe d'un shell) reste appelé par son nom, son dossier en tête du `PATH`. Dans les deux cas, le lancement pose `NoDefaultCurrentDirectoryInExePath=1`, que chaque plugin déclare (Antigravity CLI, Gemini CLI, Mistral Vibe ; Copilot CLI et Codex appellent déjà leur chemin entier, Copilot en doublant sous PowerShell chaque apostrophe qu'il lit comme `'`).
- **Le jeton retiré des fichiers de l'interface.** À la fin de l'interface, le jeton du serveur d'Escouade est révoqué, et le cœur l'ôte aussi des fichiers que le lancement a écrits (le `mcp_config.json` d'Antigravity CLI), comme il l'ôtait déjà à la fin du process.
- **Un plugin ne dit tenue que la clôture qu'il tient.** La clôture d'un plugin de première main est crue sur parole (`fence_by_client`) ; un plugin dont l'interface ne la tient pas la refuse et le dit (Copilot CLI : voir *Copilot CLI en plugin*).

- **Un dossier entier en tête du `PATH`** (ESC-433). Le dossier d'`escouade-hook` ne va en tête du `PATH` d'une interface que s'il est entier : un lecteur et sa racine (`C:\`, jamais `C:`, le dossier courant de ce lecteur) ou un partage (`\\hôte\partage`), sans `;` ni `"`, qui le couperaient ou en feraient un autre. Sinon le `PATH` reste tel quel : un dossier qui n'est pas entier remettrait un dossier courant devant (escouade-acp 0.1.6 `path_first`, pour Gemini CLI et Mistral Vibe ; Antigravity CLI a le même garde).
- **Le jeton des hooks reste dans l'environnement** (ESC-433). Les commandes d'une interface héritent d'`ESCOUADE_HOOK_TOKEN`, que le cœur pose : Copilot CLI retire à ses hooks aussi une variable de `--secret-env-vars` (essayé sur 1.0.98), et sans sandbox, tout ce qu'`escouade-hook` lit, une commande de l'agent peut le lire. Ce jeton ne sert qu'à dire l'état de cet agent.

## Depuis ESC-470 : les fichiers d'un lancement, la longueur d'un message

SEC-06 et SEC-08 de l'audit de la 2.2.0 ; ce qui suit l'emporte sur les lignes plus haut qui en disent moins.

- **Un fichier d'un lancement est jugé là où il atterrit.** Sous le dossier de l'agent comme à côté du fichier privé d'une interface, le chemin est d'abord jugé tel qu'il est écrit (absolu, sous le dossier, sans `..`), puis ses liens et ses jonctions sont suivis aussi loin qu'il existe, comme pour les capacités `fs/*` : un fichier qu'un lien du dossier mènerait ailleurs est refusé (« … qu'un lien du dossier de l'agent mène ailleurs : l'agent ne démarre pas »), un lien qui ne mène nulle part aussi. Vaut pour le lancement d'un agent, de son interface, d'une question ponctuelle, d'une lecture de compte, et pour un fichier écrit pendant qu'il tourne.
- **À côté du fichier privé d'une interface**, un plugin écrit le fichier lui-même, ou un nom qui commence par le sien (`<fichier>.<…>`, `<radical>.<…>`, fichier ou dossier comme `a1.copilot-plugin/hooks/hooks.json`) **qui finit par une extension de réglages** : `json`, `jsonc`, `json5`, `toml`, `yaml`, `yml`, `md`, `txt`, `lock`. Un nom de programme (`settings.cmd`, `.bat`, `.ps1`, `.sh`, `.exe` à côté de `settings.json`) est refusé, comme un dossier sous le nom du fichier privé lui-même.
- **Un message d'un harness fait 64 Mio au plus**, encadré par `Content-Length` ou sur une ligne. Au-delà, ou pour une ligne d'en-tête de plus de 8 Kio, la lecture s'arrête sur une erreur, jamais sur une allocation faite sur la foi de la longueur annoncée (qui arrêtait l'app) ; en deçà, le corps est lu au fil de ce qui arrive. Une lecture de compte (`account/read`) dont une ligne dépasse échoue avec cette erreur ; une ligne trop longue de la sortie d'un agent est laissée de côté et notée au journal, et la lecture continue. 64 Mio : un message porte au plus un événement, une réponse, ou une conversation rendue entière à son chargement avec ce que ses outils ont lu (un fichier, une image en base64) ; les plus gros font quelques Mio.

## Un plugin qui a oublié un agent (ESC-562)

Un plugin oublie un agent qui vit quand son instance repart sans lui : plugin mis à jour ou réinstallé, permission retirée ou redonnée, langue changée. Avant, l'agent n'était rattaché que s'il trouvait le plugin au repos. Si un autre appelant le redémarrait d'abord (un autre agent du même plugin, la lecture d'un quota, une vue), l'agent restait « not attached » jusqu'au bout, avec un avertissement par lot dans sa conversation.

- **L'instance suivante connaît les agents.** Un plugin oublié garde pour son instance suivante les agents qui lui étaient attachés et leurs dossiers. Elle les reçoit avant toute autre chose, quel que soit celui qui la démarre. Un agent qui finit entre-temps en est retiré.
- **Une réponse « non attaché » se répare seule.** Un plugin peut répondre `-32602` et `no agent <clé>: it was not attached`, comme le font tous les plugins de harness de première main. Le cœur lui redonne alors l'agent, puis refait le même appel une fois. Cela vaut pour un lot du harness (`agent/frames`), un message, une interruption, un changement de modèle, d'effort ou de mode, une réponse à une carte, le quota, un titre et une commande. Aucun lot n'est perdu et rien n'est dit. Le protocole ne change pas : les plugins publiés en profitent tels quels.
- **Un rattachement refusé se dit une fois.** Le plugin peut refuser l'agent qu'on lui redonne, ou ne pas répondre. La conversation le dit alors en une seule ligne : « Le plugin de <harness> a oublié cet agent et ne l'a pas repris (<raison>) : l'agent s'arrête, sa session est gardée. Envoie-lui un message pour le relancer ; si ça recommence, relance le plugin dans Réglages › Plugins. ». Le harness s'arrête et le tour finit en erreur sur cette ligne, sans la redire. Le message suivant relance l'agent, qui est donné au plugin à neuf.
- **Un attach refusé au redémarrage d'un plugin**, après un plantage, se dit de même sur l'agent concerné, après un nouvel essai. Il ne reste plus seulement dans le journal du plugin.

## Un projet privé sur le poste et un plugin tiers (SEC-02, ESC-590 ; SEC-02b, ESC-623)

La vérification de la clôture par le lancement (« chaque chemin refusé figure dans le lancement ») cherche chaque chemin comme un mot des arguments, des variables et des fichiers : elle ne prouve pas que le harness l'applique (test W-04 de l'audit de la 2.2.0). Cette clôture tient aussi les dossiers des projets privés hors de portée des agents des autres projets. Depuis ESC-590 et ESC-623 :

- **tant qu'un projet privé existe sur le poste**, le harness d'un plugin tiers (ni le plugin qui le sert ni celui qui le décrit n'est `dev.escouade.*`) ne démarre pour aucun agent, de quelque projet qu'il soit, privé ou non, quoi que dise son lancement : le cœur le refuse avant de demander quoi que ce soit au plugin (`Spawn::private`, vrai dès qu'un projet du poste est privé), après l'avoir déjà refusé au niveau du projet (voir *Projets privés*, « Les harness des plugins tiers ») ;
- **sans projet privé**, il n'y a pas de clôture à tenir, et le harness tiers démarre comme avant ;
- **pour un plugin de première main**, la vérification reste celle d'avant ; il reste le seul cru sur parole (`fence_by_client`).

Un plugin tiers ne peut pas, aujourd'hui, prouver sa clôture autrement : le contrat ne le permet pas (une preuve vérifiable, comme un argument nommé ou un fichier de règles au format connu, demanderait de le changer, avec le kit et le SDK).
