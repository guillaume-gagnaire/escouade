# Garder chaud le cache des agents Claude Code : l'étude (ESC-980)

Étude du 2026-12-21 sur Claude Code 2.1.353, demandée ainsi : « Crée un plugin autowarm pour Claude Code, pour garder le cache chaud automatiquement (étudie la meilleure façon de le configurer). »

**Conclusion en bref.** Le mécanisme marche, et il est mesuré : une copie jetable de la conversation (`claude --resume <session> --fork-session`) relit tout le contexte de l'agent depuis le cache (49 134 tokens lus, 333 écrits), et la session de l'agent reste intacte au bit près. **Un plugin seul ne peut pas le faire** : les faits ne donnent ni la session, ni le dossier, ni le compte, ni l'état du cache, et `proc/spawn` ne peut pas rejouer le lancement de l'agent (son compte, son serveur MCP, ses variables). Il faut toucher au plugin de harness `claude` et au cœur. La 2.3.0 étant figée, **l'étude s'arrête là** : le changement minimal est décrit au §6, pour la 2.4, à soumettre à l'utilisateur.

## 1. Le problème

Un agent Claude Code qui attend (une réponse, une revue, le chef au repos) laisse expirer son cache. Claude Code écrit pour 1 h sur un abonnement (mesuré : `ephemeral_1h_input_tokens`, §2.2). Le message suivant réécrit alors tout le contexte en cache au tarif d'une écriture d'une heure (**2 ×** le prix de l'entrée), au lieu de le relire (**0,025 × à 0,1 ×** selon le modèle, §3.1).

Ce que dit la documentation d'Anthropic (skill `claude-api`, `shared/prompt-caching.md`, « Choosing the TTL ») :

- « A cache read refreshes the entry's timer at no additional cost, on either TTL » : **une lecture repousse l'expiration de toute la durée de l'entrée** (5 min ou 1 h), sans supplément.
- La durée se compte **depuis le début** de la requête qui lit ou écrit, pas depuis sa fin : une longue génération mange le délai.
- Le cache est une correspondance de préfixe, dans l'ordre `tools` → `system` → `messages` : un octet changé invalide tout ce qui suit. Le modèle, la réflexion et l'effort en font partie.
- Prix : lecture 0,1 × l'entrée (0,05 × sur Opus 5.5 et Sonnet 5.5, 0,025 × sur Fable 5.2) ; écriture 1,25 × pour 5 min, 2 × pour 1 h.
- La documentation propose elle-même ce « keep-alive » : une requête à `max_tokens: 0` juste avant l'expiration, qui ne paie qu'une lecture. Claude Code ne permet pas `max_tokens: 0` : on paie en plus quelques tokens de réponse (4 à 100 mesurés).

## 2. Les mécanismes comparés, et la mesure

### 2.1 Les pistes

| Piste | Verdict |
| --- | --- |
| **A. Une copie de la conversation** : `claude -p "." --resume <session> --fork-session --no-session-persistence`, avec les arguments, les variables et le compte de l'agent | **Retenue.** Mesurée au §2.2 : elle relit tout le contexte, n'écrit que quelques centaines de tokens, ne touche pas la session de l'agent et ne laisse aucune conversation sur le disque |
| B. Un message dans la conversation de l'agent | Écartée : il pollue la conversation (chaque réchauffement devient un tour que l'agent relit à jamais et que l'utilisateur voit), il peut faire agir l'agent (un « ok » lu comme une consigne), il allonge le contexte. Rien n'est venu la défendre |
| C. Une requête directe à l'API (`max_tokens: 0`, la méthode d'Anthropic) | Exclue : les jetons de connexion de Claude Code ne servent pas à l'API, et il faudrait reconstruire à l'octet près la requête de Claude Code (outils, consigne, en-têtes) |
| D. `claude --resume <session>` sans `--fork-session` | Écartée : elle écrit dans la session de l'agent |

### 2.2 La mesure (conversation jetable)

Six appels, tous sur **une conversation jetable que j'ai créée** dans un dossier vide du scratchpad (jamais celle d'un autre agent ni de l'utilisateur), avec Claude Haiku 5.5 pour dépenser le moins possible, et `--strict-mcp-config` sans serveur MCP. Le compte est celui de la machine (`~/.claude`). Les variables `CLAUDE*` de ma propre session étaient retirées, `CLAUDE_CODE_ARTIFACT=1` posé comme pour un agent d'Escouade. Les fichiers créés ont été effacés à la fin (§7).

| # | Essai | Lu en cache | Écrit en cache (1 h) | Sortie | Ce qu'il montre |
| --- | --- | ---: | ---: | ---: | --- |
| 1 | Conversation neuve : « Réponds seulement : prêt. » | 30 161 | 18 974 | 5 | Le contexte de départ fait ≈ 49 100 tokens ; Claude Code écrit **pour 1 h** (`ephemeral_1h_input_tokens`, rien en 5 min). Les 30 161 lus viennent d'un préfixe d'outils et de consigne déjà en cache, partagé avec d'autres sessions de même configuration |
| 2 | **Copie** (`--resume 1 --fork-session`, `--max-turns 1`), « . » | **49 134** | **333** | 102 | **Le réchauffement marche** : tout le contexte est relu, seuls la dernière réponse et le nouveau message s'écrivent. La session 1 est **intacte** (même SHA-256 avant et après), la copie a son propre fichier |
| 3 | Copie avec un `--append-system-prompt` différent | 49 139 | 332 | 4 | Une consigne ajoutée différente **ne casse pas** le cache à la reprise : Claude Code 2.1.353 enregistre la consigne système de la conversation à sa première requête et la renvoie telle quelle à chaque reprise (`--system-prompt-snapshot`, `on` par défaut, dans `claude --help`) |
| 4 | Copie avec `--no-session-persistence`, `--permission-mode bypassPermissions`, et le message « lance `echo essai > marker.txt` » | 49 139 | 357 | 88 | **`--max-turns 1` n'empêche pas un outil de tourner** : le fichier a été créé. Et `--no-session-persistence` n'écrit pas de conversation (mais laisse `~/.claude/file-history/<id>` et `session-env/<id>`, vides) |
| 5 | Le même, avec `--settings` d'un crochet `PreToolUse` qui refuse tout (`exit 2`) | 49 139 | 357 | 90 | **Le garde-fou marche** : l'outil est refusé (`permission_denials`), aucun fichier, et le cache est relu pareil (un crochet ne change ni les outils ni la consigne) |
| 6 | Copie avec un outil retiré (`--disallowedTools Bash`) | **0** | **44 137** | 4 | **La liste des outils doit être identique** : un seul outil en moins, et tout est réécrit au tarif d'une heure. C'est le cas qui coûte : un réchauffement raté coûte autant qu'une reprise à froid |

Coût de l'ensemble (`total_cost_usd` de Claude Code, au prix de l'API) : 0,0041 + 0,0047 + 0,0047 + 0,0047 + 0,0047 + 0,0129 ≈ **0,036 $**. Quota de l'abonnement : 64 % de la semaine avant comme après (`get_usage`), donc invisible au pour cent près.

### 2.3 Ce qui doit être identique, ce qui ne l'est pas

- **Doit l'être** : les outils (intégrés, ceux de chaque serveur MCP, dans le même ordre ; donc la même `--mcp-config`, les mêmes `--disallowedTools`, les mêmes variables qui en ajoutent, comme `CLAUDE_CODE_ARTIFACT`, et la même version de `claude`), le modèle, l'effort et la réflexion (la documentation le dit), le compte (`CLAUDE_CONFIG_DIR` : le cache est celui de l'organisation), et le dossier (`--resume` cherche la session sous le dossier de travail).
- **N'a pas à l'être** : la consigne système, enregistrée avec la conversation (essai 3) ; le mode d'autorisation et les crochets (essais 4 et 5).
- **Risque à tenir** : les agents d'Escouade chargent les serveurs MCP de l'utilisateur (pas de `--strict-mcp-config`), dont les connecteurs claude.ai. Si l'un d'eux change ses outils entre le lancement de l'agent et le réchauffement (un connecteur ajouté, une connexion expirée), la copie ne relit rien et réécrit tout (essai 6). D'où la règle du §4 : **un réchauffement qui lit moins de 90 % du contexte arrête les réchauffements de cet agent**.

## 3. L'économie

### 3.1 Le calcul

Soit C le contexte de l'agent, en tokens, et p le prix d'un token d'entrée du modèle. La part de C déjà gardée chaude par d'autres agents (les outils et la consigne communs, 30 161 tokens à l'essai 1) ne se paie pas : seule compte la part propre à l'agent, C′.

- **Reprise à froid** : C′ écrits pour 1 h, soit **2 · C′ · p**.
- **Un réchauffement** : C lus, soit **r · C · p** (r = 0,1, ou 0,05 sur Opus 5.5 et Sonnet 5.5, 0,025 sur Fable 5.2), plus quelques centaines de tokens écrits et une réponse de 4 à 100 tokens, négligeables.
- **Reprise chaude** : la vraie requête suivante relit au lieu d'écrire : elle coûte r · C · p au lieu de 2 · C′ · p.

Garder chaud pendant N réchauffements rapporte, si l'agent reprend : 2 · C′ − (N + 1) · r · C. Si l'agent ne reprend jamais (abandonné, archivé), tout est perdu : N · r · C.

| Modèle | Entrée p | Lecture (r) | Écriture 1 h | Un réchauffement d'un contexte de 150 000 | Une reprise à froid de 150 000 | Réchauffements qui valent une reprise à froid |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Opus 5.5 | 4 $/M | 0,20 $/M (0,05 ×) | 8 $/M | 0,03 $ | 1,20 $ | 39 |
| Sonnet 5.5 | 2 $/M | 0,10 $/M (0,05 ×) | 4 $/M | 0,015 $ | 0,60 $ | 39 |
| Fable 5.2 | 8 $/M | 0,20 $/M (0,025 ×) | 16 $/M | 0,03 $ | 2,40 $ | 79 |
| Haiku 5.5 | 0,10 $/M | 0,01 $/M (0,1 ×) | 0,20 $/M | 0,0015 $ | 0,03 $ | 19 |

(Prix du skill `claude-api`, mis en cache le 2026-11-03 ; la dernière colonne suppose C′ = C, (2 − r) / r.)

**Quand ça cesse de valoir la peine.** Avec un réchauffement toutes les 50 minutes (§4), N réchauffements couvrent N × 50 min d'attente. Sur Opus 5.5, garder chaud 4 h coûte 5 réchauffements, soit 0,25 C, contre 2 C pour une reprise à froid : il suffit que l'agent reprenne dans ces 4 h **une fois sur huit** (p > 0,25 / 1,95 ≈ 13 %). Sur 8 h (10 réchauffements), une fois sur quatre (26 %). Sur Haiku 5.5, 4 h demandent une reprise sur quatre (5 × 0,1 / 1,9 ≈ 26 %). Au-delà d'une nuit, on paie pour des agents qu'on ne reprendra peut-être pas.

**Quand la part propre est petite** (un agent neuf : à l'essai 1, une conversation vide pèse déjà ≈ 49 000 tokens sans serveur MCP, dont 30 161 relus d'un préfixe commun), C′ est petit et le réchauffement lit tout C : il peut coûter plus qu'il ne rapporte. D'où un seuil de contexte (§4).

### 3.2 Sur un abonnement

Sur un abonnement, on ne paie pas en dollars mais en quota (fenêtres de 5 h et de la semaine). Les six essais n'ont pas bougé la jauge (64 % avant et après, au pour cent près) : **ce que coûte une lecture en quota ne se mesure pas à cette finesse**. Anthropic ne publie pas comment une lecture du cache compte dans les limites d'un abonnement. Je ne l'invente pas : le garde-fou de quota du §4 est là pour ça, et la mesure reste à faire sur des journées réelles (comparer la jauge d'un jour avec et sans réchauffement).

## 4. Les réglages par défaut, et pourquoi

| Réglage | Défaut | Pourquoi |
| --- | --- | --- |
| **Allumé** | **Éteint** | Il dépense du quota sans geste de l'utilisateur : on l'allume soi-même |
| Portée | Pour tous les agents Claude Code ; un projet peut l'éteindre ou l'allumer pour lui (réglage de portée `project`) ; un agent peut être exclu depuis son menu | Le cas courant est « tout » ; un projet d'essai ou un agent jetable s'excluent |
| **Agents visés** | Harness Claude Code ; cache chaud (`CacheHeat.ttl` connu, pas `broken`) ; **au repos** (`idle`) ; ni fini, ni en erreur, ni archivé ; compte pas à sa limite ; contexte **≥ 60 000 tokens** et **< 85 % de sa fenêtre** | Le reste n'a pas de cache à garder, ou le perd déjà. Au-dessous de 60 000, la part propre de l'agent est faible face aux ≈ 49 000 tokens d'outils, de consigne et de contexte de départ (essai 1, sans serveur MCP ; davantage avec), dont une bonne part est commune et gardée chaude par d'autres agents (§3.1). Au-dessus de 85 %, le message ajouté peut déclencher la compaction automatique dans la copie : une requête de résumé, chère, pour rien. `waiting` (une question ou une autorisation qui attend) n'est pas visé dans un premier temps : la reprise d'une session dont le dernier appel d'outil n'a pas de résultat n'a pas été essayée |
| **Moment** | Cache d'une heure : **50 min** après la dernière requête qui l'a servi ; cache de 5 min : **3 min 30** après | `CacheHeat::at` est l'heure où l'usage est arrivé, après la génération, alors que la durée court depuis son début (§1) : la marge absorbe une génération de plusieurs minutes, puis le lancement de la copie (1 à 2 s mesurées, plus la connexion des serveurs MCP). Les réchauffements suivants partent 50 min après le début du précédent |
| **Durée maximale** | **4 h** de repos (5 réchauffements), puis on laisse refroidir ; réglable de 1 à 12 h | Couvre un ticket en revue, une réunion, un déjeuner. Sur Opus 5.5, rentable dès qu'un agent sur huit reprend dans la fenêtre (§3.1). Une nuit (8 à 12 h) se choisit, elle ne se subit pas |
| **Garde-fou de quota** | Plus rien dès que la semaine **ou** la fenêtre de 5 h du compte dépasse **80 %**, ni quand le pilote auto est en pause de quota | Le réchauffement est un confort : il cède la place au travail. 80 % laisse un cinquième de la semaine aux vrais tours |
| **Garde-fou d'échec** | Un réchauffement qui lit moins de **90 %** du contexte attendu arrête ceux de cet agent jusqu'à son prochain tour ; deux de suite sur un compte arrêtent ceux du compte pour la journée | Un raté coûte une reprise à froid entière (essai 6) : il ne doit jamais se répéter |
| **App fermée** | Rien | Les minuteurs vivent dans l'app. À la relance, un agent dont le cache est encore chaud (son état est gardé, `AgentMeta::heat`) reprend son calendrier ; un cache expiré ne se rattrape pas |

Le réchauffement lui-même : `--resume <session> --fork-session --no-session-persistence --max-turns 1`, le message « . », le crochet `PreToolUse` qui refuse tout (essai 5) ajouté aux réglages de l'agent (Claude Code ne lit que le dernier `--settings` : le fichier doit les réunir), toute autorisation demandée refusée, la copie tuée à son premier résultat, puis `file-history/<id>` et `session-env/<id>` de la copie effacés.

## 5. Où le mettre

### 5.1 Ce que voit un plugin aujourd'hui

| Il faut | Un plugin à part (`dev.escouade.autowarm`) | Le plugin de harness `claude` | Le cœur |
| --- | --- | --- | --- |
| L'id de session | Non : aucun fait ne le dit (`src-tauri/src/facts.rs` : `agent.created` donne le harness et le modèle, `agent.status` le statut, `turn.ended` la fin du tour, sans usage) | Oui (il traduit le flux de l'agent) | Oui |
| Le dossier de l'agent | Non : `proc/spawn` n'accepte `dir: "agent"` qu'avec la clé d'un agent prêtée au plugin (`agent/attach` d'un harness, ou un environnement de lancement) ; « l'`agent.id` d'un fait n'ouvre rien » (`crates/escouade-plugins/src/procs.rs`, `folder`) | Oui (clé d'`agent/attach`) | Oui |
| Le modèle, l'effort, le mode | Le modèle à la création seulement, ni ses changements ni l'effort | Oui (`LaunchParams`) | Oui |
| Le compte (`CLAUDE_CONFIG_DIR`) | Non : `proc/spawn` donne l'environnement réseau d'un agent, pas la variable de son compte, que le cœur pose lui-même (`accountVar`) | Non pour `engine/launch` (le cœur la pose), le dossier n'est dit qu'à la vue terminal (`TerminalParams::config_dir`) | Oui |
| Le serveur MCP d'Escouade (le fichier qui porte le jeton) et ses variables | Non | Oui, le chemin (`escouade_file`), mais c'est le cœur qui lance | Oui |
| L'usage du tour, avec sa part 1 h | Non | Oui (il le traduit en `TurnUsage`) | Oui (`CacheHeat`) |
| Le quota du compte | Non | Par `account/read`, à part | Oui |
| Lancer `claude` comme l'agent | Non (ni dossier, ni compte, ni MCP) | Seulement par `proc/spawn` : pas la clôture, ni le Job object, ni les variables du compte du lancement d'un agent | Oui : c'est déjà ce qu'il fait pour une copie d'agent (`StartAt::Fork`) |

**Un plugin à part ne peut donc rien réchauffer**, et `engine/oneShot` ne sert pas non plus : il lance « une question, sans session, sans réglages de l'utilisateur, sans serveur MCP » (`OneShotParams`).

### 5.2 Comment le thermomètre voit un réchauffement

Le thermomètre (`crates/escouade-model/src/heat.rs`, `src/lib/heat.svelte.ts`) ne connaît que les requêtes **de l'agent lui-même**, lues dans son flux. La copie est un autre process : sans changement, le thermomètre descend à 0 °C à l'échéance d'origine alors que le cache est chaud, et l'en-tête annonce un prochain message « à froid » qui ne l'est pas. Il faut que le réchauffement passe par le cœur, qui lit l'usage de la copie et, s'il a relu au moins 90 % du contexte, avance `CacheHeat::at` au début du réchauffement (la durée reste celle du cache), sans compter ce tour comme un tour de l'agent. Le détail dit « Réchauffé à 14 h 05 (2 sur 5) », et le coût du réchauffement s'ajoute au coût de l'agent (ce n'est pas une économie : la barre d'état ne le compte pas dans « Cache aujourd'hui »).

### 5.3 Le choix

| Option | Pour | Contre |
| --- | --- | --- |
| Un plugin à part | S'installe à la demande, hors de l'amorce | Impossible sans ouvrir aux plugins la session, le dossier, le compte et le lancement d'un agent : une surface neuve et forte (un plugin tiers pourrait dépenser le quota et parler dans les sessions des agents) |
| Le plugin `claude` seul | Il sait comment il lance `claude` | Il ne lance pas : le cœur le fait. Le thermomètre et le quota restent au cœur |
| **Le cœur, avec le plugin `claude` qui décrit le lancement** | Le cœur a tout : l'état de chaque agent, son cache, le quota, le lancement d'une copie, le thermomètre | Un changement de l'app, donc pas dans la 2.3.0 figée |

**Retenu : le cœur et le plugin `claude`**, derrière un réglage éteint par défaut.

## 6. Le changement minimal, et sa version

La 2.3.0 est figée (seuls les correctifs y entrent) et ceci est une fonction neuve : **il irait dans la 2.4**, à soumettre à l'utilisateur. Il touche `escouade-plugin-protocol` (un champ ajouté, publié sur crates.io avant que le plugin en dépende), le plugin `claude` (une version mineure) et le cœur.

1. **Protocole** : `StartAt::Warm { of }` (ou un drapeau `warm` sur `LaunchParams`), ignoré d'un plugin ancien, qui ne réchauffe alors pas.
2. **Plugin `claude`** : pour `Warm`, les arguments de l'agent tels quels (modèle, effort, mode, `--mcp-config`, `--settings`, `--add-dir`, `--disallowedTools`, `CLAUDE_CODE_ARTIFACT`), plus `--resume=<of> --fork-session --no-session-persistence --max-turns 1`, et le crochet `PreToolUse` qui refuse tout, ajouté au fichier de réglages qu'il écrit déjà. Ses tests, avec le faux `claude` : on fourche toujours, on n'écrit jamais dans la session de l'agent, aucun outil ne tourne.
3. **Cœur** : un calendrier de réchauffement à côté du minuteur unique du thermomètre (les règles du §4) ; le lancement de la copie comme celui d'une copie d'agent (même compte, même clôture, même Job object), ses demandes d'autorisation refusées, le process tué à son premier `result`, ses dossiers `file-history` et `session-env` effacés ; l'usage lu, `CacheHeat` avancé (§5.2), le garde-fou d'échec appliqué.
4. **Réglages** : Réglages › Comptes et harness › Claude Code : « Garder le cache chaud » (éteint), « Pendant au plus » (4 h), « Jusqu'à ce que le quota atteigne » (80 %) ; la même bascule par projet ; « Ne pas garder chaud » au menu d'un agent.
5. **Spec** : la page « Température du cache » dit que le thermomètre montre aussi un réchauffement, et la phrase « Escouade n'envoie jamais de message pour garder un cache chaud » devient « … sauf si on l'a allumé ».

À essayer avant de livrer, sur une conversation jetable : la reprise d'un agent `waiting` (un appel d'outil sans résultat), un réchauffement sur Opus 5.5 avec l'effort et la réflexion d'un agent réel, et le coût en quota sur une journée.

## 7. Le bilan des essais

- Six appels de `claude` (Haiku 5.5), le 2026-12-21 entre 10 h 56 et 10 h 58 UTC, tous dans un dossier jetable du scratchpad, sur une conversation créée pour l'occasion : 0,036 $ au prix de l'API, rien de visible sur la jauge de l'abonnement (64 % de la semaine avant et après).
- Effacés ensuite : le dossier de projet `~/.claude/projects/<dossier jetable>/` (trois conversations), les `~/.claude/file-history/<id>` et `~/.claude/session-env/<id>` des six sessions, et le dossier jetable. `~/.claude.json` n'a reçu aucune entrée pour ce dossier (54 projets avant et après).
- Aucune conversation ni aucun fichier d'un autre agent ou de l'utilisateur touchés ; rien de publié ; aucun changement de l'app.
